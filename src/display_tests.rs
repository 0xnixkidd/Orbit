use super::*;
use crate::gfx::Engine;
#[test]
fn hit_targets_native_and_letterbox() {
    let _e = Engine::init();
    let mut m = Menu::new();
    for (w, h) in [
        (1280, 720),
        (1366, 768),
        (1920, 1080),
        (1024, 768),
        (3840, 2160),
    ] {
        let c = Canvas::for_size(w, h);
        m.render(&c);
        let scale = (w as f32 / 1600.).min(h as f32 / 900.);
        let (x, y) = c.virtual_point(
            w as f32 / 2. - 380. * scale,
            h as f32 / 2. - 90. * scale,
            w,
            h,
        );
        assert_eq!(m.hit(x, y), Some(Target::Tile(1)));
        if let Some(dir) = std::env::var_os("ORBIT_SNAPSHOTS") {
            let path = std::path::PathBuf::from(dir).join(format!("size-{w}.png"));
            c.save(path.to_str().unwrap());
        }
    }
}
