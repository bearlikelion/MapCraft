#pragma once

#include <godot_cpp/classes/resource_format_loader.hpp>

namespace godot {

// Loads .mcmap files as scenes in a running game, without importing them first.
class MapCraftLoader : public ResourceFormatLoader {
	GDCLASS(MapCraftLoader, ResourceFormatLoader)

protected:
	static void _bind_methods();

public:
	// What the load of p_path is on right now, empty when it is not loading. Safe from any thread.
	static Dictionary get_load_status(const String &p_path);

	PackedStringArray _get_recognized_extensions() const override;
	bool _handles_type(const StringName &p_type) const override;
	String _get_resource_type(const String &p_path) const override;
	bool _exists(const String &p_path) const override;
	Variant _load(const String &p_path, const String &p_original_path, bool p_use_sub_threads, int32_t p_cache_mode) const override;
};

} // namespace godot
