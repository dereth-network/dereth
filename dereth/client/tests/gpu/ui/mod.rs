//! The user interface on a real device: font and text rasterisation, element fills and tiling,
//! edit-field highlights, the drag ghost, keyboard focus and the typing barrier, the escape and
//! action keys, the shipped key bindings, and the saved screen layout; and the Horizon interface's
//! pixels.

mod drag_after_resize;
mod edit_field_selection_highlight;
mod escape_and_action_arms;
mod fill_and_erase;
mod font_rasterisation;
mod horizon_pixels;
mod interface_scale;
mod panel_pixel_residuals;
mod plugin_windows;
mod text_outline_pass;
mod tiling_and_rotation;
