//! The extension of Zed for cotl. The grammar and the queries beside it give the
//! colours; this code says one thing, how the server is started: the program `cotl`
//! with the word `lsp`.

use zed_extension_api::settings::LspSettings;
use zed_extension_api::{self as zed, Command, LanguageServerId, Result, Worktree};

struct Cotl;

impl zed::Extension for Cotl {
    fn new() -> Self {
        Cotl
    }

    /// The program is the `cotl` on the path of the project's shell. It runs with
    /// that shell's environment and with the word `lsp`; the settings under
    /// `lsp.cotl.binary` may name other arguments and add to the environment.
    ///
    /// Where the settings name a program there, Zed does not ask here: it starts
    /// that program itself, with the arguments that the settings name beside it and
    /// with no other.
    fn language_server_command(
        &mut self,
        server: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Command> {
        let Some(command) = worktree.which("cotl") else {
            return Err("the program `cotl` is not on the path: `lsp.cotl.binary` \
                in the settings names it, as `path`, with `arguments` that are `lsp`"
                .to_string());
        };
        let named = LspSettings::for_worktree(server.as_ref(), worktree)
            .ok()
            .and_then(|settings| settings.binary);
        let (arguments, added) = match named {
            Some(named) => (named.arguments, named.env),
            None => (None, None),
        };
        let mut env = worktree.shell_env();
        env.extend(added.into_iter().flatten());
        Ok(Command {
            command,
            args: arguments.unwrap_or_else(|| vec!["lsp".to_string()]),
            env,
        })
    }
}

zed::register_extension!(Cotl);
