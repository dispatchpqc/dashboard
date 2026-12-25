fn main() {
    slint_build::compile("ui/workhub.slint").expect("Failed to compile ui/workhub.slint");

    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("src/app.ico");
        res.set("ProductName", "SUN PhuQuoc WorkHub");
        res.set("FileDescription", "SUN PhuQuoc Airways - WorkHub AIO (Slint)");
        let _ = res.compile();
    }
}
