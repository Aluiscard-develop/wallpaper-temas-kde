//! Lo que comparten la CLI, el rotador y la ventana.

pub mod cliente;
pub mod desinstalar;
pub mod rotador;
pub mod servicio;

pub use servicio::Servicio;

/// Segundos desde el arranque del proceso: reloj monótono para los temporizadores.
pub fn segundos_monotonos() -> u64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static INICIO: OnceLock<Instant> = OnceLock::new();
    INICIO.get_or_init(Instant::now).elapsed().as_secs()
}

/// Semilla para barajar: la hora y el pid bastan (no es criptográfico).
pub fn semilla() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    // Solo interesan los bits bajos.
    #[allow(clippy::cast_possible_truncation)]
    let bajos = nanos as u64;
    bajos ^ (u64::from(std::process::id()) << 32)
}
