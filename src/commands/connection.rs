use crate::commands::ctx::Ctx;
use crate::resp::write::*;

pub fn handle(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    let cmd = &ctx.cmd;

    match name {
        "PING" => {
            if cmd.len() > 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'ping' command",
                ));
            }
            if cmd.len() >= 2 {
                Some(resp_bulk(cmd[1]))
            } else {
                Some(resp_simple("PONG"))
            }
        }

        "ECHO" => {
            if cmd.len() != 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'echo' command",
                ));
            }

            Some(resp_bulk(cmd[1]))
        }

        "SELECT" => {
            if cmd.len() != 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'select' command",
                ));
            }

            let idx: usize = match crate::commands::helpers::db_index_arg(
                cmd[1],
                crate::commands::helpers::applying_stream(ctx),
            ) {
                Some(n) if n >= 0 && (n as usize) < ctx.config.databases => n as usize,
                Some(_) => return Some(resp_error("ERR DB index is out of range")),
                None => return Some(resp_error("ERR value is not an integer or out of range")),
            };

            // Before the first write that could be made there.
            ctx.repl_state.note_database_selected(idx);
            *ctx.selected_db = idx;
            Some(resp_simple("OK"))
        }

        "DEBUG" => crate::commands::debug_cmd::handle(ctx),

        _ => None, // ← tells the router this module doesn't handle it
    }
}
