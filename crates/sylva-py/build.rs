fn main() {
    // macOS leaves the interpreter's symbols to be found when Python loads the module.
    pyo3_build_config::add_extension_module_link_args();
}
