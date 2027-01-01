//! The operator calls a run's driver with its context
//! (`Exports::drive`): `driver.run` of the world gets the ctx's JSON text,
//! as `tehas_plugin_api::ctx::Ctx` writes it, and its answer comes back.

use std::time::Duration;

use tehas_operator::{Ended, Imports, Limits, Operator};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::ctx::Ctx;
use wasmtime::component::Component;

const HOOK: &str = include_str!("../../../../api/plugin-ctx.hook.json");

fn drive(wat: &str, ctx: &Ctx) -> Result<wasmtime::Result<Result<String, Error>>, Ended> {
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), wat).expect("the component compiles");
    let imports = Imports::new(&operator);
    let limits = Limits::for_timeout(Duration::from_secs(30));
    operator.run(&component, &imports, limits, (), |exports| {
        Ok(exports.drive(ctx))
    })
}

#[test]
fn the_driver_is_handed_the_ctx_as_its_json_text() {
    let ctx = Ctx::read(HOOK).expect("the hook's sample reads");
    let answer = drive(include_str!("../drive/echo.wat"), &ctx)
        .expect("the run ends")
        .expect("the driver is called");
    assert_eq!(answer, Ok(ctx.text()));
    assert_eq!(Ctx::read(&answer.unwrap()), Ok(ctx));
}

#[test]
fn a_component_with_no_driver_fails_naming_the_interface() {
    let ctx = Ctx::read(HOOK).unwrap();
    let got = drive("(component)", &ctx).expect("the run ends");
    let e = got.expect_err("no driver to call");
    assert!(e.to_string().contains("/driver@2.0.0"), "{e}");
}
