use super::*;
use crate::gfx::Engine;
#[link(name = "user32")]
extern "system" {
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(src: isize) -> isize;
    fn DeleteDC(dc: isize) -> i32;
    fn CreateCompatibleBitmap(dc: isize, w: i32, h: i32) -> isize;
    fn SelectObject(dc: isize, obj: isize) -> isize;
    fn DeleteObject(obj: isize) -> i32;
    fn GetPixel(dc: isize, x: i32, y: i32) -> u32;
}
#[test]
fn paint_tv_modes() {
    let _engine = Engine::init();
    let c = Canvas::new();
    let mut m = Menu::new();
    m.render(&c);
    unsafe {
        let desktop = GetDC(0);
        let dc = CreateCompatibleDC(desktop);
        assert_ne!(dc, 0);
        for (w, h) in [(1280, 720), (1366, 768), (1920, 1080)] {
            let bmp = CreateCompatibleBitmap(desktop, w, h);
            assert_ne!(bmp, 0);
            let prev = SelectObject(dc, bmp);
            c.show(dc, w, h, false);
            // BGR samples from a white section of the Play button, red YouTube tile and dark footer.
            let color = |x: i32, y: i32| GetPixel(dc, x * w / 1600, y * h / 900);
            let red = color(350, 675);
            let white = color(110, 477);
            let navy = color(806, 889);
            assert!(
                red & 255 > 155 && (red >> 8) & 255 < 110 && (red >> 16) & 255 < 115,
                "red {red:X} for {w}"
            );
            assert!(
                white & 255 > 235 && (white >> 8) & 255 > 235 && (white >> 16) & 255 > 235,
                "white {white:X} for {w}"
            );
            assert!(
                navy & 255 < 25 && (navy >> 16) & 255 < 50,
                "navy {navy:X} for {w}"
            );
            SelectObject(dc, prev);
            DeleteObject(bmp);
        }
        DeleteDC(dc);
        ReleaseDC(0, desktop);
    }
}
