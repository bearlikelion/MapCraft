#include "mapcraft_loader.h"

#include <godot_cpp/classes/file_access.hpp>
#include <godot_cpp/classes/json.hpp>
#include <godot_cpp/classes/time.hpp>
#include <godot_cpp/variant/utility_functions.hpp>

#include <map>
#include <mutex>
#include <string>

#include "mapcraft_builder.h"

namespace godot {

namespace {

// Standard strings, since these statics outlive Godot's allocator.
struct Load {
	std::string step;
	std::string detail;
	std::string timings;
	int64_t done = 0;
	int64_t total = 0;
	uint64_t started = 0;
	uint64_t step_started = 0;
};

std::mutex loads_mutex;
std::map<std::string, Load> loads;

std::string plain(const String &p_text) {
	return std::string(p_text.utf8().get_data());
}

void close_step(Load &r_load, uint64_t p_now) {
	if (!r_load.step.empty()) {
		r_load.timings += (r_load.timings.empty() ? "" : ", ") + r_load.step + " " + std::to_string(p_now - r_load.step_started) + " ms";
	}
	r_load.step_started = p_now;
}

// Lists a load in the status table for as long as it runs, then prints how long each step took.
class LoadReport {
	std::string path;
	String name;

public:
	LoadReport(const String &p_path) :
			path(plain(p_path)), name(p_path.get_file()) {
		const uint64_t now = Time::get_singleton()->get_ticks_msec();
		std::lock_guard<std::mutex> lock(loads_mutex);
		Load load;
		load.started = now;
		load.step_started = now;
		loads[path] = load;
	}

	void update(const String &p_step, const String &p_detail, int64_t p_done, int64_t p_total) {
		const uint64_t now = Time::get_singleton()->get_ticks_msec();
		const std::string step = plain(p_step);
		std::lock_guard<std::mutex> lock(loads_mutex);
		Load &load = loads[path];
		if (load.step != step) {
			close_step(load, now);
			load.step = step;
		}
		load.detail = plain(p_detail);
		load.done = p_done;
		load.total = p_total;
	}

	~LoadReport() {
		const uint64_t now = Time::get_singleton()->get_ticks_msec();
		Load load;
		{
			std::lock_guard<std::mutex> lock(loads_mutex);
			load = loads[path];
			loads.erase(path);
		}
		close_step(load, now);
		UtilityFunctions::print("MapCraft: ", name, " took ", now - load.started, " ms (", String::utf8(load.timings.c_str()), ")");
	}
};

} // namespace

void MapCraftLoader::_bind_methods() {
	ClassDB::bind_static_method("MapCraftLoader", D_METHOD("get_load_status", "path"), &MapCraftLoader::get_load_status);
}

Dictionary MapCraftLoader::get_load_status(const String &p_path) {
	Load load;
	{
		std::lock_guard<std::mutex> lock(loads_mutex);
		const auto found = loads.find(plain(p_path));
		if (found == loads.end()) {
			return Dictionary();
		}
		load = found->second;
	}
	const uint64_t now = Time::get_singleton()->get_ticks_msec();
	Dictionary status;
	status["step"] = String::utf8(load.step.c_str());
	status["detail"] = String::utf8(load.detail.c_str());
	status["done"] = load.done;
	status["total"] = load.total;
	status["step_msec"] = now - load.step_started;
	status["elapsed_msec"] = now - load.started;
	return status;
}

PackedStringArray MapCraftLoader::_get_recognized_extensions() const {
	PackedStringArray out;
	out.push_back("mcmap");
	out.push_back("mcpck");
	return out;
}

bool MapCraftLoader::_handles_type(const StringName &p_type) const {
	return p_type == StringName("PackedScene");
}

String MapCraftLoader::_get_resource_type(const String &p_path) const {
	const String extension = p_path.get_extension().to_lower();
	return extension == "mcmap" || extension == "mcpck" ? "PackedScene" : "";
}

bool MapCraftLoader::_exists(const String &p_path) const {
	return FileAccess::file_exists(p_path);
}

Variant MapCraftLoader::_load(const String &p_path, const String &p_original_path, bool p_use_sub_threads, int32_t p_cache_mode) const {
	LoadReport report(p_path);
	report.update("Reading map file", String(), 0, 0);
	Dictionary parsed;
	String error;
	Error read = mapcraft_read_map(p_path, parsed, error);
	if (read != OK) {
		UtilityFunctions::push_error("MapCraft: ", error);
		return read;
	}
	MapCraftBuildOptions options;
	options.source_path = p_path;
	options.on_progress = [&report](const String &p_step, const String &p_detail, int64_t p_done, int64_t p_total) {
		report.update(p_step, p_detail, p_done, p_total);
	};
	Ref<PackedScene> scene;
	Error err = mapcraft_pack(parsed, p_path.get_file().get_basename(), options, scene, error);
	if (err != OK) {
		UtilityFunctions::push_error("MapCraft: ", p_path, ": ", error);
		return err;
	}
	return scene;
}

} // namespace godot
