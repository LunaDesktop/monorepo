//! Widgets on the libLuna facade: a themed button, click handling and a label.
//!
//! Run: `cargo run -p libluna --example widgets` (requires a Wayland compositor).

use libluna::prelude::*;
use libluna::widgets::{Button, ButtonVariant, PaintCtx};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = AppConfig::new("Widgets libLuna").initial_size(480, 240);
    let button = Button::new("Kliknij").variant(ButtonVariant::Suggested);
    let mut clicks = 0u32;

    run(config, move |frame: &mut Frame| {
        let (w, h) = (frame.size.width, frame.size.height);
        let rect = Rect::from_xywh((w - 200.0) / 2.0, (h - 40.0) / 2.0 - 16.0, 200.0, 40.0);

        for event in frame.events {
            if let Event::PointerButton(pe) = event {
                if pe.button == PointerButton::Left
                    && pe.state == ButtonState::Pressed
                    && button.click_at(rect, pe.position)
                {
                    clicks += 1;
                }
            }
        }

        let theme = &frame.theme;
        let scene = &mut *frame.scene;
        scene.fill_rect(Rect::from_xywh(0.0, 0.0, w, h), theme.colors.window_bg);

        let mut ctx = PaintCtx::new(scene, theme, frame.text);
        button.paint(&mut ctx, rect);
        ctx.label_center(
            w / 2.0,
            rect.bottom() + 36.0,
            &format!("Kliknięcia: {clicks}"),
            theme.typography.body.size,
            400,
            theme.colors.text,
        );
    })
}
