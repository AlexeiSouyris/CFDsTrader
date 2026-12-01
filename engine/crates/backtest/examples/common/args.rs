//! Lectura de flags de la línea de comandos, compartida por los ejemplos.

/// Saca de `args` el flag `name` y su valor (`None` si el flag no está o no tiene valor).
pub fn take(args: &mut Vec<String>, name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    let v = args.get(i + 1).cloned();
    args.drain(i..(i + 2).min(args.len()));
    v
}
