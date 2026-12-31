use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=data/fabric.gresource.xml");
    println!("cargo:rerun-if-changed=data/rocks.ioa.Fabric.svg");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("fabric.gresource");
    let status = Command::new("glib-compile-resources")
        .args(["--sourcedir=data", "data/fabric.gresource.xml", "--target"])
        .arg(output)
        .status()
        .expect("run glib-compile-resources from the GLib development tools");
    assert!(status.success(), "failed to compile Fabric resources");
}
