//! Wild Cards of Azeroth: benilla plus the lobby (host your world from inside the game, join a
//! friend's with a lobby code). Everything else Wild Cards adds runs on the server and in the
//! Wild Cards addon.

mod lobby;

use benilla_app::BuildId;
use bevy::prelude::*;

fn main() -> benilla_app::AppExit {
    let build = BuildId {
        version: env!("CARGO_PKG_VERSION"),
        describe: env!("BENILLA_GIT_DESCRIBE"),
        sha: env!("BENILLA_GIT_SHA"),
        short: env!("BENILLA_GIT_SHORT"),
        date: env!("BENILLA_GIT_DATE"),
        profile: env!("BENILLA_PROFILE"),
        project_dir: env!("BENILLA_PROJECT_DIR"),
        ..Default::default()
    };
    benilla_app::run_with(build, |app| {
        app.add_plugins(WildCardsPlugin);
    })
}

struct WildCardsPlugin;

impl Plugin for WildCardsPlugin {
    fn build(&self, app: &mut App) {
        lobby::remember_home_login();
        benilla_app::seed_every_vm(app, |script| {
            if let Err(e) = lobby::register(script.lua()) {
                error!("wild cards: installing the lobby functions: {e}");
            }
            if let Err(e) = script.run(lobby::GLUE_HOOKS) {
                error!("wild cards: installing the lobby login hooks: {e}");
            }
        });
        app.add_systems(Startup, name_window);
    }
}

const WINDOW_TITLE: &str = "Wild Cards of Azeroth";

fn name_window(mut windows: Query<&mut Window>) {
    for mut window in &mut windows {
        window.title = WINDOW_TITLE.to_string();
    }
}
