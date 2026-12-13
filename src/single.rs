//! Trava de instância única: um DevStation por usuário, para não duplicar a
//! bandeja nem a janela de Configurações. O sistema solta a trava ao sair.

use std::fs::{File, TryLockError};

pub(crate) struct Guard {
    _file: Option<File>,
}

/// `None` quando outro DevStation já está aberto.
pub(crate) fn acquire() -> Option<Guard> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let user = std::env::var("USER").unwrap_or_else(|_| "default".to_string());
    let path = dir.join(format!("devstation-{user}.lock"));
    let file = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .ok();
    // Só a trava ocupada barra: sem poder criar o arquivo, o app abre mesmo assim.
    if let Some(Err(TryLockError::WouldBlock)) = file.as_ref().map(File::try_lock) {
        return None;
    }
    Some(Guard { _file: file })
}
