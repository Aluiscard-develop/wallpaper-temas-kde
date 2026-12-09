fn main() {
    // fluent sigue el modo claro u oscuro del sistema. La información de depuración solo en debug:
    // la necesita el backend de pruebas para encontrar elementos.
    let depuracion = std::env::var("PROFILE").is_ok_and(|p| p == "debug");
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent".into())
        .with_debug_info(depuracion);
    slint_build::compile_with_config("ui/app.slint", config)
        .expect("no se pudo compilar la interfaz");
}
