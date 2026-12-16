use crate::modules::calc::model::{CellPos, CellValue, Sheet};
use cairo::{Context, Format, ImageSurface};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use parking_lot::RwLock;

/// Tipo de gráfico soportado
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartType {
    Bar,
    BarStacked,
    BarHorizontal,
    Line,
    LineSmooth,
    Pie,
    Doughnut,
    Scatter,
    Area,
    AreaStacked,
    Combo,
}

/// Configuración visual del gráfico
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartStyle {
    pub background_color: [f64; 4],      // RGBA
    pub plot_area_color: [f64; 4],
    pub grid_color: [f64; 4],
    pub axis_color: [f64; 4],
    pub text_color: [f64; 4],
    pub series_colors: Vec<[f64; 4]>,    // Paleta por serie
    pub font_family: String,
    pub title_font_size: f64,
    pub axis_font_size: f64,
    pub legend_font_size: f64,
    pub show_grid: bool,
    pub show_legend: bool,
    pub show_data_labels: bool,
    pub legend_position: LegendPosition,
    pub bar_gap_ratio: f64,              // 0.0 - 1.0
    pub line_width: f64,
    pub point_radius: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LegendPosition {
    Right,
    Bottom,
    Top,
    Left,
    None,
}

impl Default for ChartStyle {
    fn default() -> Self {
        Self {
            background_color: [1.0, 1.0, 1.0, 1.0],
            plot_area_color: [1.0, 1.0, 1.0, 1.0],
            grid_color: [0.85, 0.85, 0.85, 1.0],
            axis_color: [0.4, 0.4, 0.4, 1.0],
            text_color: [0.2, 0.2, 0.2, 1.0],
            series_colors: vec![
                [0.12, 0.47, 0.71, 1.0],  // Blue
                [0.83, 0.18, 0.18, 1.0],  // Red
                [0.18, 0.65, 0.33, 1.0],  // Green
                [0.95, 0.61, 0.07, 1.0],  // Orange
                [0.58, 0.24, 0.73, 1.0],  // Purple
                [0.09, 0.63, 0.72, 1.0],  // Teal
                [0.89, 0.34, 0.51, 1.0],  // Pink
                [0.40, 0.40, 0.40, 1.0],  // Gray
            ],
            font_family: "Sans".to_string(),
            title_font_size: 16.0,
            axis_font_size: 11.0,
            legend_font_size: 11.0,
            show_grid: true,
            show_legend: true,
            show_data_labels: false,
            legend_position: LegendPosition::Right,
            bar_gap_ratio: 0.2,
            line_width: 2.0,
            point_radius: 4.0,
        }
    }
}

/// Datos del gráfico (rangos de celdas)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartData {
    pub categories_range: Option<CellRange>,   // Eje X / categorías (ej. A1:A10)
    pub series: Vec<ChartSeries>,              // Cada serie = un rango Y
    pub title: String,
    pub x_axis_title: String,
    pub y_axis_title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartSeries {
    pub name: String,                          // Nombre de la serie (ej. "Ventas 2024")
    pub values_range: CellRange,               // Rango de valores (ej. B1:B10)
    pub color_index: Option<usize>,            // Índice en paleta (None = auto)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellRange {
    pub start: CellPos,
    pub end: CellPos,
}

impl CellRange {
    pub fn new(start: CellPos, end: CellPos) -> Self {
        Self { start, end }
    }

    pub fn rows(&self) -> u32 {
        self.end.row.saturating_sub(self.start.row) + 1
    }

    pub fn cols(&self) -> u32 {
        self.end.col.saturating_sub(self.start.col) + 1
    }

    pub fn contains(&self, pos: CellPos) -> bool {
        pos.row >= self.start.row && pos.row <= self.end.row
            && pos.col >= self.start.col && pos.col <= self.end.col
    }
}

/// Gráfico completo (modelo)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chart {
    pub id: String,
    pub chart_type: ChartType,
    pub data: ChartData,
    pub style: ChartStyle,
    pub position: ChartPosition,
    pub size: ChartSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChartPosition {
    pub x: f64,   // En puntos desde esquina sup-izq de la hoja
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChartSize {
    pub width: f64,
    pub height: f64,
}

impl Default for ChartSize {
    fn default() -> Self {
        Self { width: 600.0, height: 400.0 }
    }
}

/// Motor de renderizado de gráficos
pub struct ChartRenderer {
    style: ChartStyle,
}

impl ChartRenderer {
    pub fn new(style: ChartStyle) -> Self {
        Self { style }
    }

    /// Renderiza el gráfico a una superficie Cairo (PNG/PDF/SVG)
    pub fn render(&self, chart: &Chart, sheet: &Sheet, width: f64, height: f64) -> Result<ImageSurface, ChartError> {
        let surface = ImageSurface::create(Format::ARgb32, width as i32, height as i32)
            .map_err(|_| ChartError::SurfaceCreation)?;
        let ctx = Context::new(&surface).map_err(|_| ChartError::ContextCreation)?;

        // Fondo
        self.draw_background(&ctx, width, height);

        // Extraer datos numéricos de la hoja
        let (categories, series_data) = self.extract_data(chart, sheet)?;

        // Calcular área de dibujo (margins para ejes/leyenda)
        let margins = self.calculate_margins(&ctx, width, height, chart, &categories, &series_data);
        let plot_x = margins.left;
        let plot_y = margins.top;
        let plot_width = width - margins.left - margins.right;
        let plot_height = height - margins.top - margins.bottom;

        // Dibujar ejes y grid
        if self.style.show_grid {
            self.draw_grid(&ctx, plot_x, plot_y, plot_width, plot_height, &categories, &series_data);
        }
        self.draw_axes(&ctx, plot_x, plot_y, plot_width, plot_height, &categories, &series_data);

        // Dibujar series según tipo
        match chart.chart_type {
            ChartType::Bar | ChartType::BarStacked => {
                self.draw_bars(&ctx, plot_x, plot_y, plot_width, plot_height, &series_data, chart.chart_type == ChartType::BarStacked);
            }
            ChartType::BarHorizontal => {
                self.draw_horizontal_bars(&ctx, plot_x, plot_y, plot_width, plot_height, &series_data);
            }
            ChartType::Line | ChartType::LineSmooth => {
                self.draw_lines(&ctx, plot_x, plot_y, plot_width, plot_height, &series_data, chart.chart_type == ChartType::LineSmooth);
            }
            ChartType::Pie | ChartType::Doughnut => {
                self.draw_pie(&ctx, plot_x, plot_y, plot_width.min(plot_height), &series_data, chart.chart_type == ChartType::Doughnut);
            }
            ChartType::Scatter => {
                self.draw_scatter(&ctx, plot_x, plot_y, plot_width, plot_height, &series_data);
            }
            ChartType::Area | ChartType::AreaStacked => {
                self.draw_area(&ctx, plot_x, plot_y, plot_width, plot_height, &series_data, chart.chart_type == ChartType::AreaStacked);
            }
            ChartType::Combo => {
                // Por defecto: barras + línea en segunda serie
                self.draw_bars(&ctx, plot_x, plot_y, plot_width, plot_height, &series_data, false);
                if series_data.len() > 1 {
                    self.draw_lines(&ctx, plot_x, plot_y, plot_width, plot_height, &series_data[1..], false);
                }
            }
        }

        // Leyenda
        if self.style.show_legend && series_data.len() > 1 {
            self.draw_legend(&ctx, width, height, &series_data, margins);
        }

        // Título
        if !chart.data.title.is_empty() {
            self.draw_title(&ctx, width, height, &chart.data.title);
        }

        // Labels de datos
        if self.style.show_data_labels {
            self.draw_data_labels(&ctx, plot_x, plot_y, plot_width, plot_height, &series_data);
        }

        surface.flush();
        Ok(surface)
    }

    fn draw_background(&self, ctx: &Context, width: f64, height: f64) {
        let [r, g, b, a] = self.style.background_color;
        ctx.set_source_rgba(r, g, b, a);
        ctx.rectangle(0.0, 0.0, width, height);
        ctx.fill().ok();
    }

    struct Margins {
        left: f64,
        right: f64,
        top: f64,
        bottom: f64,
    }

    fn calculate_margins(&self, ctx: &Context, width: f64, height: f64, chart: &Chart, categories: &[String], series_data: &[SeriesValues]) -> Margins {
        let mut left = 60.0;   // Eje Y + título
        let mut right = 20.0;
        let mut top = 50.0;    // Título
        let mut bottom = 50.0; // Eje X

        // Ajustar por título
        if !chart.data.title.is_empty() {
            top += self.style.title_font_size + 10.0;
        }

        // Ajustar por leyenda
        if self.style.show_legend && series_data.len() > 1 {
            match self.style.legend_position {
                LegendPosition::Right => right += 140.0,
                LegendPosition::Bottom => bottom += 40.0,
                LegendPosition::Top => top += 40.0,
                LegendPosition::Left => left += 140.0,
                LegendPosition::None => {}
            }
        }

        // Ajustar por labels de ejes
        if !chart.data.y_axis_title.is_empty() {
            left += 20.0;
        }
        if !chart.data.x_axis_title.is_empty() {
            bottom += 20.0;
        }

        Margins { left, right, top, bottom }
    }

    fn draw_grid(&self, ctx: &Context, x: f64, y: f64, width: f64, height: f64, categories: &[String], series_data: &[SeriesValues]) {
        let [r, g, b, a] = self.style.grid_color;
        ctx.set_source_rgba(r, g, b, a);
        ctx.set_line_width(0.5);
        ctx.set_dash(&[4.0, 4.0], 0.0);

        // Grid horizontal (basado en valores Y)
        if let Some((min_val, max_val)) = self.value_range(series_data) {
            let steps = 5;
            for i in 0..=steps {
                let ratio = i as f64 / steps as f64;
                let py = y + height - ratio * height;
                ctx.move_to(x, py);
                ctx.line_to(x + width, py);
            }
        }

        // Grid vertical (categorías)
        if !categories.is_empty() {
            let cat_width = width / categories.len() as f64;
            for i in 0..=categories.len() {
                let px = x + i as f64 * cat_width;
                ctx.move_to(px, y);
                ctx.line_to(px, y + height);
            }
        }

        ctx.stroke().ok();
        ctx.set_dash(&[], 0.0);
    }

    fn draw_axes(&self, ctx: &Context, x: f64, y: f64, width: f64, height: f64, categories: &[String], series_data: &[SeriesValues]) {
        let [r, g, b, a] = self.style.axis_color;
        ctx.set_source_rgba(r, g, b, a);
        ctx.set_line_width(1.0);

        // Eje X
        ctx.move_to(x, y + height);
        ctx.line_to(x + width, y + height);
        // Eje Y
        ctx.move_to(x, y);
        ctx.line_to(x, y + height);
        ctx.stroke().ok();

        // Ticks y labels X
        ctx.select_font_face(&self.style.font_family, cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        ctx.set_font_size(self.style.axis_font_size);
        let [tr, tg, tb, ta] = self.style.text_color;
        ctx.set_source_rgba(tr, tg, tb, ta);

        if !categories.is_empty() {
            let cat_width = width / categories.len() as f64;
            for (i, cat) in categories.iter().enumerate() {
                let px = x + (i as f64 + 0.5) * cat_width;
                let extents = ctx.text_extents(cat).unwrap();
                ctx.move_to(px - extents.width() / 2.0, y + height + 20.0);
                ctx.show_text(cat).ok();
            }
        }

        // Ticks y labels Y
        if let Some((min_val, max_val)) = self.value_range(series_data) {
            let steps = 5;
            for i in 0..=steps {
                let ratio = i as f64 / steps as f64;
                let val = min_val + (max_val - min_val) * ratio;
                let py = y + height - ratio * height;
                // Tick
                ctx.move_to(x - 5.0, py);
                ctx.line_to(x, py);
                ctx.stroke().ok();
                // Label
                let label = if (max_val - min_val).abs() > 1000.0 {
                    format!("{:.0}", val)
                } else {
                    format!("{:.1}", val)
                };
                let extents = ctx.text_extents(&label).unwrap();
                ctx.move_to(x - extents.width() - 8.0, py + extents.height() / 2.0);
                ctx.show_text(&label).ok();
            }
        }

        // Títulos de ejes
        if !chart.data.y_axis_title.is_empty() {
            ctx.save();
            ctx.translate(x - 40.0, y + height / 2.0);
            ctx.rotate(-std::f64::consts::FRAC_PI_2);
            ctx.show_text(&chart.data.y_axis_title).ok();
            ctx.restore();
        }
        if !chart.data.x_axis_title.is_empty() {
            ctx.move_to(x + width / 2.0 - 50.0, y + height + 45.0);
            ctx.show_text(&chart.data.x_axis_title).ok();
        }
    }

    #[derive(Debug, Clone)]
    struct SeriesValues {
        name: String,
        values: Vec<f64>,
        color: [f64; 4],
    }

    fn extract_data(&self, chart: &Chart, sheet: &Sheet) -> Result<(Vec<String>, Vec<SeriesValues>), ChartError> {
        let mut categories = Vec::new();
        let mut series_data = Vec::new();

        // Categorías (eje X)
        if let Some(cat_range) = &chart.data.categories_range {
            for row in cat_range.start.row..=cat_range.end.row {
                let pos = CellPos::new(cat_range.start.col, row);
                let cell = sheet.get_cell(pos);
                categories.push(cell.computed_value.as_ref().unwrap_or(&cell.value).as_text());
            }
        } else {
            // Si no hay categorías, usar índices de la primera serie
            if let Some(first_series) = chart.data.series.first() {
                let count = first_series.values_range.rows();
                for i in 0..count {
                    categories.push((i + 1).to_string());
                }
            }
        }

        // Series (eje Y)
        for (idx, series) in chart.data.series.iter().enumerate() {
            let mut values = Vec::new();
            for row in series.values_range.start.row..=series.values_range.end.row {
                let pos = CellPos::new(series.values_range.start.col, row);
                let cell = sheet.get_cell(pos);
                values.push(cell.computed_value.as_ref().unwrap_or(&cell.value).as_number().unwrap_or(0.0));
            }

            let color_idx = series.color_index.unwrap_or(idx % self.style.series_colors.len());
            let color = self.style.series_colors[color_idx];

            series_data.push(SeriesValues {
                name: series.name.clone(),
                values,
                color,
            });
        }

        Ok((categories, series_data))
    }

    fn value_range(&self, series_data: &[SeriesValues]) -> Option<(f64, f64)> {
        let mut min_val = f64::INFINITY;
        let mut max_val = f64::NEG_INFINITY;
        for s in series_data {
            for &v in &s.values {
                min_val = min_val.min(v);
                max_val = max_val.max(v);
            }
        }
        if min_val.is_infinite() { None } else { Some((min_val, max_val)) }
    }

    fn draw_bars(&self, ctx: &Context, x: f64, y: f64, width: f64, height: f64, series_data: &[SeriesValues], stacked: bool) {
        if series_data.is_empty() || series_data[0].values.is_empty() { return; }

        let cat_count = series_data[0].values.len();
        let series_count = series_data.len();
        let cat_width = width / cat_count as f64;
        let bar_total_width = cat_width * (1.0 - self.style.bar_gap_ratio);
        let bar_width = if stacked { bar_total_width } else { bar_total_width / series_count as f64 };
        let gap = cat_width * self.style.bar_gap_ratio / 2.0;

        let (min_val, max_val) = self.value_range(series_data).unwrap_or((0.0, 1.0));
        let zero_ratio = if max_val > 0.0 && min_val < 0.0 {
            (-min_val) / (max_val - min_val)
        } else if min_val >= 0.0 {
            1.0
        } else {
            0.0
        };
        let zero_y = y + height - zero_ratio * height;

        for (si, series) in series_data.iter().enumerate() {
            let [r, g, b, a] = series.color;
            ctx.set_source_rgba(r, g, b, a);

            let mut cumulative = vec![0.0; cat_count];

            for (ci, &val) in series.values.iter().enumerate() {
                let val_ratio = (val - min_val) / (max_val - min_val).max(0.001);
                let bar_height = val_ratio.abs() * height;
                let bar_y = if val >= 0.0 {
                    zero_y - bar_height
                } else {
                    zero_y
                };

                let bar_x = if stacked {
                    x + ci as f64 * cat_width + gap
                } else {
                    x + ci as f64 * cat_width + gap + si as f64 * bar_width
                };

                ctx.rectangle(bar_x, bar_y, bar_width, bar_height);
                ctx.fill().ok();

                if stacked {
                    cumulative[ci] += val;
                }
            }
        }
    }

    fn draw_horizontal_bars(&self, ctx: &Context, x: f64, y: f64, width: f64, height: f64, series_data: &[SeriesValues]) {
        // Similar a draw_bars pero intercambiando X/Y
        if series_data.is_empty() || series_data[0].values.is_empty() { return; }

        let cat_count = series_data[0].values.len();
        let series_count = series_data.len();
        let cat_height = height / cat_count as f64;
        let bar_total_height = cat_height * (1.0 - self.style.bar_gap_ratio);
        let bar_height = bar_total_height / series_count as f64;
        let gap = cat_height * self.style.bar_gap_ratio / 2.0;

        let (min_val, max_val) = self.value_range(series_data).unwrap_or((0.0, 1.0));

        for (si, series) in series_data.iter().enumerate() {
            let [r, g, b, a] = series.color;
            ctx.set_source_rgba(r, g, b, a);

            for (ci, &val) in series.values.iter().enumerate() {
                let val_ratio = (val - min_val) / (max_val - min_val).max(0.001);
                let bar_width = val_ratio.abs() * width;
                let bar_x = x;
                let bar_y = y + ci as f64 * cat_height + gap + si as f64 * bar_height;

                ctx.rectangle(bar_x, bar_y, bar_width, bar_height);
                ctx.fill().ok();
            }
        }
    }

    fn draw_lines(&self, ctx: &Context, x: f64, y: f64, width: f64, height: f64, series_data: &[SeriesValues], smooth: bool) {
        if series_data.is_empty() || series_data[0].values.is_empty() { return; }

        let cat_count = series_data[0].values.len();
        let (min_val, max_val) = self.value_range(series_data).unwrap_or((0.0, 1.0));

        for series in series_data {
            let [r, g, b, a] = series.color;
            ctx.set_source_rgba(r, g, b, a);
            ctx.set_line_width(self.style.line_width);
            ctx.set_line_cap(cairo::LineCap::Round);
            ctx.set_line_join(cairo::LineJoin::Round);

            let points: Vec<(f64, f64)> = series.values.iter().enumerate().map(|(i, &val)| {
                let ratio = i as f64 / (cat_count - 1).max(1) as f64;
                let px = x + ratio * width;
                let val_ratio = (val - min_val) / (max_val - min_val).max(0.001);
                let py = y + height - val_ratio * height;
                (px, py)
            }).collect();

            if smooth && points.len() >= 3 {
                // Curva suave (Catmull-Rom simplificada)
                ctx.move_to(points[0].0, points[0].1);
                for i in 0..points.len() - 1 {
                    let p0 = if i > 0 { points[i - 1] } else { points[0] };
                    let p1 = points[i];
                    let p2 = points[i + 1];
                    let p3 = if i + 2 < points.len() { points[i + 2] } else { points[i + 1] };

                    let cp1x = p1.0 + (p2.0 - p0.0) / 6.0;
                    let cp1y = p1.1 + (p2.1 - p0.1) / 6.0;
                    let cp2x = p2.0 - (p3.0 - p1.0) / 6.0;
                    let cp2y = p2.1 - (p3.1 - p1.1) / 6.0;

                    ctx.curve_to(cp1x, cp1y, cp2x, cp2y, p2.0, p2.1);
                }
            } else {
                ctx.move_to(points[0].0, points[0].1);
                for p in &points[1..] {
                    ctx.line_to(p.0, p.1);
                }
            }
            ctx.stroke().ok();

            // Puntos
            ctx.set_source_rgba(r, g, b, a);
            for p in points {
                ctx.arc(p.0, p.1, self.style.point_radius, 0.0, 2.0 * std::f64::consts::PI);
                ctx.fill().ok();
            }
        }
    }

    fn draw_pie(&self, ctx: &Context, x: f64, y: f64, size: f64, series_data: &[SeriesValues], doughnut: bool) {
        if series_data.is_empty() { return; }

        // Usar primera serie para pie
        let series = &series_data[0];
        let total: f64 = series.values.iter().sum();
        if total == 0.0 { return; }

        let radius = size / 2.0 * 0.8;
        let center_x = x + size / 2.0;
        let center_y = y + size / 2.0;
        let inner_radius = if doughnut { radius * 0.5 } else { 0.0 };

        let mut start_angle = -std::f64::consts::FRAC_PI_2; // Empezar arriba

        for (i, &val) in series.values.iter().enumerate() {
            let slice_angle = (val / total) * 2.0 * std::f64::consts::PI;
            let end_angle = start_angle + slice_angle;

            let color_idx = i % self.style.series_colors.len();
            let [r, g, b, a] = self.style.series_colors[color_idx];
            ctx.set_source_rgba(r, g, b, a);

            if inner_radius > 0.0 {
                // Doughnut: path con arco interno
                ctx.move_to(center_x + inner_radius * start_angle.cos(), center_y + inner_radius * start_angle.sin());
                ctx.arc(center_x, center_y, radius, start_angle, end_angle);
                ctx.arc_negative(center_x, center_y, inner_radius, end_angle, start_angle);
                ctx.close_path();
            } else {
                // Pie normal
                ctx.move_to(center_x, center_y);
                ctx.arc(center_x, center_y, radius, start_angle, end_angle);
                ctx.close_path();
            }
            ctx.fill().ok();

            start_angle = end_angle;
        }
    }

    fn draw_scatter(&self, ctx: &Context, x: f64, y: f64, width: f64, height: f64, series_data: &[SeriesValues]) {
        // Scatter necesita dos series (X e Y) o una serie con pares
        // Implementación simplificada: usa índice como X
        if series_data.is_empty() { return; }

        let cat_count = series_data[0].values.len();
        let (min_val, max_val) = self.value_range(series_data).unwrap_or((0.0, 1.0));

        for series in series_data {
            let [r, g, b, a] = series.color;
            ctx.set_source_rgba(r, g, b, a);

            for (i, &val) in series.values.iter().enumerate() {
                let ratio_x = i as f64 / (cat_count - 1).max(1) as f64;
                let px = x + ratio_x * width;
                let val_ratio = (val - min_val) / (max_val - min_val).max(0.001);
                let py = y + height - val_ratio * height;

                ctx.arc(px, py, self.style.point_radius * 1.5, 0.0, 2.0 * std::f64::consts::PI);
                ctx.fill().ok();
            }
        }
    }

    fn draw_area(&self, ctx: &Context, x: f64, y: f64, width: f64, height: f64, series_data: &[SeriesValues], stacked: bool) {
        if series_data.is_empty() || series_data[0].values.is_empty() { return; }

        let cat_count = series_data[0].values.len();
        let (min_val, max_val) = self.value_range(series_data).unwrap_or((0.0, 1.0));
        let zero_ratio = if max_val > 0.0 && min_val < 0.0 {
            (-min_val) / (max_val - min_val)
        } else if min_val >= 0.0 {
            1.0
        } else {
            0.0
        };
        let zero_y = y + height - zero_ratio * height;

        let mut cumulative = vec![0.0; cat_count];

        for (si, series) in series_data.iter().enumerate() {
            let [r, g, b, a] = series.color;
            ctx.set_source_rgba(r, g, b, a * 0.4); // Semi-transparente

            let mut path_points = Vec::new();

            // Base line (eje cero o acumulado anterior)
            for ci in 0..cat_count {
                let base = if stacked { cumulative[ci] } else { 0.0 };
                let ratio = ci as f64 / (cat_count - 1).max(1) as f64;
                let px = x + ratio * width;
                let val_ratio = (base - min_val) / (max_val - min_val).max(0.001);
                let py = y + height - val_ratio * height;
                path_points.push((px, py));
            }

            // Top line (valores actuales + base)
            for ci in (0..cat_count).rev() {
                let base = if stacked { cumulative[ci] } else { 0.0 };
                let val = series.values[ci] + base;
                let ratio = ci as f64 / (cat_count - 1).max(1) as f64;
                let px = x + ratio * width;
                let val_ratio = (val - min_val) / (max_val - min_val).max(0.001);
                let py = y + height - val_ratio * height;
                path_points.push((px, py));
            }

            // Dibujar path
            if !path_points.is_empty() {
                ctx.move_to(path_points[0].0, path_points[0].1);
                for p in &path_points[1..] {
                    ctx.line_to(p.0, p.1);
                }
                ctx.close_path();
                ctx.fill().ok();
            }

            if stacked {
                for ci in 0..cat_count {
                    cumulative[ci] += series.values[ci];
                }
            }
        }
    }

    fn draw_legend(&self, ctx: &Context, width: f64, height: f64, series_data: &[SeriesValues], margins: Margins) {
        ctx.select_font_face(&self.style.font_family, cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        ctx.set_font_size(self.style.legend_font_size);
        let [tr, tg, tb, ta] = self.style.text_color;
        ctx.set_source_rgba(tr, tg, tb, ta);

        let item_height = self.style.legend_font_size + 4.0;
        let box_size = self.style.legend_font_size;

        match self.style.legend_position {
            LegendPosition::Right => {
                let mut y_pos = margins.top + 20.0;
                let x_pos = width - margins.right + 10.0;
                for series in series_data {
                    let [r, g, b, a] = series.color;
                    ctx.set_source_rgba(r, g, b, a);
                    ctx.rectangle(x_pos, y_pos, box_size, box_size);
                    ctx.fill().ok();

                    ctx.set_source_rgba(tr, tg, tb, ta);
                    ctx.move_to(x_pos + box_size + 6.0, y_pos + box_size - 2.0);
                    ctx.show_text(&series.name).ok();
                    y_pos += item_height;
                }
            }
            LegendPosition::Bottom => {
                let total_width: f64 = series_data.iter().map(|s| {
                    let extents = ctx.text_extents(&s.name).unwrap();
                    extents.width() + box_size + 20.0
                }).sum();
                let mut x_pos = (width - total_width) / 2.0;
                let y_pos = height - margins.bottom + 20.0;

                for series in series_data {
                    let [r, g, b, a] = series.color;
                    ctx.set_source_rgba(r, g, b, a);
                    ctx.rectangle(x_pos, y_pos, box_size, box_size);
                    ctx.fill().ok();

                    ctx.set_source_rgba(tr, tg, tb, ta);
                    ctx.move_to(x_pos + box_size + 6.0, y_pos + box_size - 2.0);
                    ctx.show_text(&series.name).ok();

                    let extents = ctx.text_extents(&series.name).unwrap();
                    x_pos += extents.width() + box_size + 20.0;
                }
            }
            _ => {} // Top/Left similar
        }
    }

    fn draw_title(&self, ctx: &Context, width: f64, height: f64, title: &str) {
        ctx.select_font_face(&self.style.font_family, cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        ctx.set_font_size(self.style.title_font_size);
        let [tr, tg, tb, ta] = self.style.text_color;
        ctx.set_source_rgba(tr, tg, tb, ta);

        let extents = ctx.text_extents(title).unwrap();
        ctx.move_to((width - extents.width()) / 2.0, 30.0);
        ctx.show_text(title).ok();
    }

    fn draw_data_labels(&self, ctx: &Context, x: f64, y: f64, width: f64, height: f64, series_data: &[SeriesValues]) {
        ctx.select_font_face(&self.style.font_family, cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        ctx.set_font_size(self.style.axis_font_size * 0.8);
        let [tr, tg, tb, ta] = self.style.text_color;
        ctx.set_source_rgba(tr, tg, tb, ta);

        let cat_count = series_data[0].values.len();
        let (min_val, max_val) = self.value_range(series_data).unwrap_or((0.0, 1.0));

        for (si, series) in series_data.iter().enumerate() {
            for (ci, &val) in series.values.iter().enumerate() {
                let ratio = ci as f64 / (cat_count - 1).max(1) as f64;
                let px = x + ratio * width;
                let val_ratio = (val - min_val) / (max_val - min_val).max(0.001);
                let py = y + height - val_ratio * height;

                let label = format!("{:.1}", val);
                let extents = ctx.text_extents(&label).unwrap();
                ctx.move_to(px - extents.width() / 2.0, py - 5.0);
                ctx.show_text(&label).ok();
            }
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ChartError {
    #[error("Failed to create Cairo surface")]
    SurfaceCreation,
    #[error("Failed to create Cairo context")]
    ContextCreation,
    #[error("Data extraction error: {0}")]
    DataExtraction(String),
    #[error("Invalid chart configuration: {0}")]
    InvalidConfig(String),
}

/// Helper para crear gráficos desde rangos A1
impl ChartData {
    pub fn from_ranges(categories: Option<&str>, series: Vec<(&str, &str)>) -> Result<Self, ChartError> {
        let categories_range = categories.map(|s| parse_range(s)).transpose()?;
        let mut chart_series = Vec::new();
        for (i, (name, range)) in series.into_iter().enumerate() {
            let values_range = parse_range(range)?;
            chart_series.push(ChartSeries {
                name: name.to_string(),
                values_range,
                color_index: Some(i),
            });
        }
        Ok(Self {
            categories_range,
            series: chart_series,
            title: String::new(),
            x_axis_title: String::new(),
            y_axis_title: String::new(),
        })
    }
}

fn parse_range(s: &str) -> Result<CellRange, ChartError> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 2 {
        return Err(ChartError::InvalidConfig(format!("Invalid range: {}", s)));
    }
    let start = CellPos::from_a1(parts[0]).ok_or_else(|| ChartError::InvalidConfig(format!("Invalid start: {}", parts[0])))?;
    let end = CellPos::from_a1(parts[1]).ok_or_else(|| ChartError::InvalidConfig(format!("Invalid end: {}", parts[1])))?;
    Ok(CellRange::new(start, end))
}

/// Integración con CalcModel
pub mod integration {
    use super::*;
    use crate::modules::calc::model::CalcModel;

    impl CalcModel {
        /// Inserta un nuevo gráfico en la hoja activa
        pub fn insert_chart(&self, chart: Chart) -> Result<String, ChartError> {
            let sheet = self.active_sheet();
            let mut charts = sheet.charts.write();
            let id = chart.id.clone();
            charts.insert(id.clone(), Arc::new(RwLock::new(chart)));
            Ok(id)
        }

        /// Actualiza un gráfico existente
        pub fn update_chart(&self, chart_id: &str, chart: Chart) -> Result<(), ChartError> {
            let sheet = self.active_sheet();
            let charts = sheet.charts.read();
            if let Some(c) = charts.get(chart_id) {
                *c.write() = chart;
                Ok(())
            } else {
                Err(ChartError::InvalidConfig("Chart not found".to_string()))
            }
        }

        /// Elimina un gráfico
        pub fn remove_chart(&self, chart_id: &str) -> bool {
            let sheet = self.active_sheet();
            let mut charts = sheet.charts.write();
            charts.remove(chart_id).is_some()
        }

        /// Renderiza un gráfico a PNG bytes
        pub fn render_chart_png(&self, chart_id: &str, width: f64, height: f64) -> Result<Vec<u8>, ChartError> {
            let sheet = self.active_sheet();
            let charts = sheet.charts.read();
            let chart_guard = charts.get(chart_id).ok_or(ChartError::InvalidConfig("Chart not found".to_string()))?;
            let chart = chart_guard.read();

            let renderer = ChartRenderer::new(chart.style.clone());
            let surface = renderer.render(&chart, &sheet, width, height)?;

            let mut png_data = Vec::new();
            surface.write_to_png(&mut std::io::Cursor::new(&mut png_data))
                .map_err(|_| ChartError::DataExtraction("PNG write failed".to_string()))?;
            Ok(png_data)
        }
    }
}