//! Compiles the values from `app.properties` into the executable.

#[path = "build_support/properties.rs"]
mod properties;

fn main() {
    println!("cargo::rerun-if-changed=app.properties");
    println!("cargo::rerun-if-changed=build_support/properties.rs");

    let result = std::fs::read_to_string("app.properties")
        .map_err(|error| error.to_string())
        .and_then(|text| properties::parse(&text));
    match result {
        Ok(values) => {
            for (key, value) in values {
                println!("cargo::rustc-env={key}={value}");
            }
        }
        Err(why) => println!("cargo::error=app.properties: {why}"),
    }
}
