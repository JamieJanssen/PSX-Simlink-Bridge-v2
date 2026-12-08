fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=psx.ico");
        let icon = "psx.ico";
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon(icon);
        resource.compile().expect("Could not embed PSX icon");
    }
}
