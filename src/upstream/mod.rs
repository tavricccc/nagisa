//! 取自「岛仔 Daozai」（<https://github.com/Renly1994/xiaotang-daozai>，MIT，見 `licenses/`）
//! 的介面與動畫基礎件，只保留島體會用到的部分：
//!
//! - `anim`：帶速度的彈簧與緩動
//! - `shape`：貼邊「瀏海」輪廓、羽化與落影
//! - `fluid`：主色淡彩、游標光暈、追光
//! - `paint`：局部座標畫布 `Card`
//! - `theme`：配色與字重（字型改為繁體中文優先）
//! - `raster`：軟體光柵器，給開發用截圖工具
#![allow(dead_code, clippy::all)]

pub mod anim;
pub mod fluid;
pub mod paint;
pub mod raster;
pub mod shape;
pub mod theme;

/// 停靠的螢幕邊。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dock {
    Top,
    Bottom,
    Left,
    Right,
}
