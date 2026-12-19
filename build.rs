fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("src/app.ico");
        res.set("ProductName", "SUN PhuQuoc WorkHub");
        res.set("FileDescription", "SUN PhuQuoc Airways - WorkHub AIO");
        let _ = res.compile();
    }
}
