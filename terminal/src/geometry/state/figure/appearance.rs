/// SVG presentation values are kept as text to preserve CSS color spaces,
/// units, percentages, and arbitrary SVG dash arrays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FigureStyle {
    pub name: String,
    pub line_color: String,
    pub fill_color: String,
    pub thickness: String,
    pub line_pattern: String,
    pub opacity: String,
}

impl Default for FigureStyle {
    fn default() -> Self {
        Self {
            name: String::new(),
            line_color: "#2563eb".into(),
            fill_color: "none".into(),
            thickness: "1".into(),
            line_pattern: "solid".into(),
            opacity: "1".into(),
        }
    }
}

impl FigureStyle {
    pub fn dash_array(value: &str) -> &str {
        match value.trim() {
            "solid" => "none",
            "dashed" => "8 4",
            "dotted" => "1 3",
            "dash-dot" => "8 4 1 4",
            value => value,
        }
    }

    pub fn stroke_width(value: &str, extra_pixels: u32) -> String {
        if extra_pixels == 0 {
            return value.to_owned();
        }
        let value = if value.parse::<f64>().is_ok() {
            format!("{value}px")
        } else {
            value.to_owned()
        };
        format!("calc({value} + {extra_pixels}px)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popular_patterns_and_custom_arrays() {
        assert_eq!(FigureStyle::dash_array("solid"), "none");
        assert_eq!(FigureStyle::dash_array("dashed"), "8 4");
        assert_eq!(FigureStyle::dash_array("dotted"), "1 3");
        assert_eq!(FigureStyle::dash_array("dash-dot"), "8 4 1 4");
        assert_eq!(FigureStyle::dash_array("  10, 2, 1, 2  "), "10, 2, 1, 2");
        assert_eq!(FigureStyle::dash_array("5% 2%"), "5% 2%");
    }

    #[test]
    fn hover_adds_to_the_chosen_width_and_preserves_units() {
        assert_eq!(FigureStyle::stroke_width("4", 0), "4");
        assert_eq!(FigureStyle::stroke_width("4", 2), "calc(4px + 2px)");
        assert_eq!(FigureStyle::stroke_width("1.5pt", 2), "calc(1.5pt + 2px)");
        assert_eq!(FigureStyle::stroke_width("2%", 2), "calc(2% + 2px)");
        assert_eq!(FigureStyle::stroke_width("1", 6), "calc(1px + 6px)");
        assert_eq!(FigureStyle::stroke_width("1.5pt", 6), "calc(1.5pt + 6px)");
    }
}
