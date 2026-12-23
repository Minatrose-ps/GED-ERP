//! Dans le navigateur, SilverDoc tourne sur un seul fil : ce qui partait « en arrière-plan » s'exécute
//! immédiatement, ce qui attendait (synchronisation, arrêt automatique) ne démarre pas.
pub mod task {
    use std::future::{Ready, ready};
    #[derive(Debug)]
    pub struct JoinError;
    impl std::fmt::Display for JoinError { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("tâche interrompue") } }
    impl std::error::Error for JoinError {}
    pub fn spawn_blocking<T>(f: impl FnOnce() -> T) -> Ready<Result<T, JoinError>> { ready(Ok(f())) }
    pub fn block_in_place<T>(f: impl FnOnce() -> T) -> T { f() }
}
pub fn spawn<F: Future>(_f: F) {}
pub mod time {
    use std::time::Duration;
    #[derive(Debug)]
    pub struct Elapsed;
    pub async fn sleep(_d: Duration) {}
    pub async fn timeout<F: Future>(_d: Duration, f: F) -> Result<F::Output, Elapsed> { Ok(f.await) }
}
pub mod process {
    use std::{ffi::OsStr, io, process::{ExitStatus, Stdio}};
    /// Aucun programme extérieur n'est joignable depuis une page web.
    pub struct Command;
    impl Command {
        pub fn new(_p: impl AsRef<OsStr>) -> Command { Command }
        pub fn args<S: AsRef<OsStr>>(&mut self, _a: impl IntoIterator<Item = S>) -> &mut Command { self }
        pub fn stdout(&mut self, _s: Stdio) -> &mut Command { self }
        pub fn stderr(&mut self, _s: Stdio) -> &mut Command { self }
        pub fn kill_on_drop(&mut self, _k: bool) -> &mut Command { self }
        pub fn status(&mut self) -> std::future::Ready<io::Result<ExitStatus>> { std::future::ready(Err(io::ErrorKind::Unsupported.into())) }
    }
}
