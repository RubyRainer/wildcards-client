//! Wild Cards of Azeroth: Lua a crate on top of benilla adds to every interface VM.
//!
//! [`seed_every_vm`] registers a seed; each time a new VM comes up (the login screens', then the
//! world's after each world entry or `/reload`), every seed runs on it once, after its FrameXML or
//! GlueXML has loaded, so a seed can both add functions and wrap the stock ones.

use benilla_ui::script::UiScript;
use bevy::prelude::*;

type Seed = Box<dyn Fn(&UiScript) + Send + Sync>;

#[derive(Resource, Default)]
struct VmSeeds {
    seeds: Vec<Seed>,
    /// The VM session last seeded ([`UiScript::session`] counts from 1, so 0 matches none).
    seeded: u64,
}

/// Run `seed` on every interface VM, once each, as it comes up.
pub fn seed_every_vm(app: &mut App, seed: impl Fn(&UiScript) + Send + Sync + 'static) {
    if !app.world().contains_resource::<VmSeeds>() {
        app.init_resource::<VmSeeds>();
        app.add_systems(Update, seed_new_vm);
    }
    app.world_mut()
        .resource_mut::<VmSeeds>()
        .seeds
        .push(Box::new(seed));
}

fn seed_new_vm(mut seeds: ResMut<VmSeeds>, mut hosted_vm: crate::script_calls::HostedVm) {
    hosted_vm.run(|script| {
        let Some(script) = script else {
            return;
        };
        let session = script.session();
        if session == seeds.seeded {
            return;
        }
        seeds.seeded = session;
        for seed in &seeds.seeds {
            seed(script);
        }
    });
}
