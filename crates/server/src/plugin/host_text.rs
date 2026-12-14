use calcite_nbt::{Compound, Tag};
use calcite_protocol::plain_text;
use serde_json::{Map, Value, json};
use wasmtime::component::Resource;

use crate::plugin::bindings::generated::pumpkin::plugin::common::{
    ArgbColor, NamedColor, RgbColor,
};
use crate::plugin::bindings::generated::pumpkin::plugin::text::{
    Host, HostTextComponent, TextComponent,
};
use crate::plugin::state::PluginState;

#[derive(Debug, Clone)]
pub enum TextContent {
    Plain(String),
    Translatable {
        key: String,
        args: Vec<PluginText>,
    },
    Keybind(String),
    Selector {
        selector: String,
        separator: Option<Box<PluginText>>,
    },
    RawNbt(Tag),
}

#[derive(Debug, Clone)]
pub enum TextClick {
    OpenUrl(String),
    OpenFile(String),
    RunCommand(String),
    SuggestCommand(String),
    ChangePage(u32),
    CopyToClipboard(String),
}

#[derive(Debug, Clone)]
pub enum TextHover {
    Text(Box<PluginText>),
    Item(String),
    Entity {
        entity_type: String,
        id: String,
        name: Option<Box<PluginText>>,
    },
}

#[derive(Debug, Clone)]
pub struct PluginText {
    pub content: TextContent,
    pub color: Option<String>,
    pub shadow_color: Option<i32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underlined: Option<bool>,
    pub strikethrough: Option<bool>,
    pub obfuscated: Option<bool>,
    pub insertion: Option<String>,
    pub font: Option<String>,
    pub click: Option<TextClick>,
    pub hover: Option<TextHover>,
    pub extra: Vec<PluginText>,
}

impl PluginText {
    pub fn plain(text: String) -> Self {
        Self {
            content: TextContent::Plain(text),
            color: None,
            shadow_color: None,
            bold: None,
            italic: None,
            underlined: None,
            strikethrough: None,
            obfuscated: None,
            insertion: None,
            font: None,
            click: None,
            hover: None,
            extra: Vec::new(),
        }
    }

    pub fn from_nbt_tag(tag: Tag) -> Self {
        match tag {
            Tag::String(text) => Self::plain(text),
            other => {
                let mut text = Self::plain(String::new());
                text.content = TextContent::RawNbt(other);
                text
            }
        }
    }

    fn is_unmodified_wrapper(&self) -> bool {
        self.color.is_none()
            && self.shadow_color.is_none()
            && self.bold.is_none()
            && self.italic.is_none()
            && self.underlined.is_none()
            && self.strikethrough.is_none()
            && self.obfuscated.is_none()
            && self.insertion.is_none()
            && self.font.is_none()
            && self.click.is_none()
            && self.hover.is_none()
            && self.extra.is_empty()
    }

    fn is_plain_unformatted(&self) -> bool {
        matches!(self.content, TextContent::Plain(_)) && self.is_unmodified_wrapper()
    }

    pub fn to_nbt(&self) -> Tag {
        if let TextContent::RawNbt(tag) = &self.content
            && self.is_unmodified_wrapper()
        {
            return tag.clone();
        }
        if self.is_plain_unformatted()
            && let TextContent::Plain(text) = &self.content
        {
            return Tag::String(text.clone());
        }
        let mut compound = Compound::new();
        match &self.content {
            TextContent::Plain(text) => {
                compound.insert("text".to_owned(), Tag::String(text.clone()));
            }
            TextContent::Translatable { key, args } => {
                compound.insert("translate".to_owned(), Tag::String(key.clone()));
                if !args.is_empty() {
                    compound.insert(
                        "with".to_owned(),
                        Tag::List(args.iter().map(Self::to_nbt).collect()),
                    );
                }
            }
            TextContent::Keybind(key) => {
                compound.insert("keybind".to_owned(), Tag::String(key.clone()));
            }
            TextContent::Selector {
                selector,
                separator,
            } => {
                compound.insert("selector".to_owned(), Tag::String(selector.clone()));
                if let Some(sep) = separator {
                    compound.insert("separator".to_owned(), sep.to_nbt());
                }
            }
            TextContent::RawNbt(tag) => {
                compound.insert("text".to_owned(), Tag::String(plain_text(tag)));
            }
        }
        if let Some(color) = &self.color {
            compound.insert("color".to_owned(), Tag::String(color.clone()));
        }
        if let Some(shadow) = self.shadow_color {
            compound.insert("shadow_color".to_owned(), Tag::Int(shadow));
        }
        for (key, flag) in [
            ("bold", self.bold),
            ("italic", self.italic),
            ("underlined", self.underlined),
            ("strikethrough", self.strikethrough),
            ("obfuscated", self.obfuscated),
        ] {
            if let Some(val) = flag {
                compound.insert(key.to_owned(), Tag::Byte(i8::from(val)));
            }
        }
        if let Some(insertion) = &self.insertion {
            compound.insert("insertion".to_owned(), Tag::String(insertion.clone()));
        }
        if let Some(font) = &self.font {
            compound.insert("font".to_owned(), Tag::String(font.clone()));
        }
        if let Some(click) = &self.click {
            let mut event = Compound::new();
            match click {
                TextClick::OpenUrl(url) => {
                    event.insert("action".to_owned(), Tag::String("open_url".to_owned()));
                    event.insert("url".to_owned(), Tag::String(url.clone()));
                }
                TextClick::OpenFile(path) => {
                    event.insert("action".to_owned(), Tag::String("open_file".to_owned()));
                    event.insert("path".to_owned(), Tag::String(path.clone()));
                }
                TextClick::RunCommand(cmd) => {
                    event.insert("action".to_owned(), Tag::String("run_command".to_owned()));
                    event.insert("command".to_owned(), Tag::String(cmd.clone()));
                }
                TextClick::SuggestCommand(cmd) => {
                    event.insert(
                        "action".to_owned(),
                        Tag::String("suggest_command".to_owned()),
                    );
                    event.insert("command".to_owned(), Tag::String(cmd.clone()));
                }
                TextClick::ChangePage(page) => {
                    event.insert("action".to_owned(), Tag::String("change_page".to_owned()));
                    event.insert("page".to_owned(), Tag::Int(*page as i32));
                }
                TextClick::CopyToClipboard(val) => {
                    event.insert(
                        "action".to_owned(),
                        Tag::String("copy_to_clipboard".to_owned()),
                    );
                    event.insert("value".to_owned(), Tag::String(val.clone()));
                }
            }
            compound.insert(
                "click_event".to_owned(),
                Tag::Compound(event.into_java_order()),
            );
        }
        if let Some(hover) = &self.hover {
            let mut event = Compound::new();
            match hover {
                TextHover::Text(text) => {
                    event.insert("action".to_owned(), Tag::String("show_text".to_owned()));
                    event.insert("value".to_owned(), text.to_nbt());
                }
                TextHover::Item(item) => {
                    event.insert("action".to_owned(), Tag::String("show_item".to_owned()));
                    event.insert("id".to_owned(), Tag::String(item.clone()));
                }
                TextHover::Entity {
                    entity_type,
                    id,
                    name,
                } => {
                    event.insert("action".to_owned(), Tag::String("show_entity".to_owned()));
                    event.insert("id".to_owned(), Tag::String(entity_type.clone()));
                    event.insert("uuid".to_owned(), Tag::String(id.clone()));
                    if let Some(name) = name {
                        event.insert("name".to_owned(), name.to_nbt());
                    }
                }
            }
            compound.insert(
                "hover_event".to_owned(),
                Tag::Compound(event.into_java_order()),
            );
        }
        if !self.extra.is_empty() {
            compound.insert(
                "extra".to_owned(),
                Tag::List(self.extra.iter().map(Self::to_nbt).collect()),
            );
        }
        Tag::Compound(compound.into_java_order())
    }

    pub fn to_json_value(&self) -> Value {
        let mut obj = Map::new();
        match &self.content {
            TextContent::Plain(text) => {
                obj.insert("text".to_owned(), Value::String(text.clone()));
            }
            TextContent::Translatable { key, args } => {
                obj.insert("translate".to_owned(), Value::String(key.clone()));
                if !args.is_empty() {
                    obj.insert(
                        "with".to_owned(),
                        Value::Array(args.iter().map(Self::to_json_value).collect()),
                    );
                }
            }
            TextContent::Keybind(key) => {
                obj.insert("keybind".to_owned(), Value::String(key.clone()));
            }
            TextContent::Selector {
                selector,
                separator,
            } => {
                obj.insert("selector".to_owned(), Value::String(selector.clone()));
                if let Some(sep) = separator {
                    obj.insert("separator".to_owned(), sep.to_json_value());
                }
            }
            TextContent::RawNbt(tag) => {
                obj.insert("text".to_owned(), Value::String(plain_text(tag)));
            }
        }
        if let Some(color) = &self.color {
            obj.insert("color".to_owned(), Value::String(color.clone()));
        }
        if let Some(shadow) = self.shadow_color {
            obj.insert("shadow_color".to_owned(), json!(shadow));
        }
        for (key, flag) in [
            ("bold", self.bold),
            ("italic", self.italic),
            ("underlined", self.underlined),
            ("strikethrough", self.strikethrough),
            ("obfuscated", self.obfuscated),
        ] {
            if let Some(val) = flag {
                obj.insert(key.to_owned(), Value::Bool(val));
            }
        }
        if let Some(insertion) = &self.insertion {
            obj.insert("insertion".to_owned(), Value::String(insertion.clone()));
        }
        if let Some(font) = &self.font {
            obj.insert("font".to_owned(), Value::String(font.clone()));
        }
        if let Some(click) = &self.click {
            let val = match click {
                TextClick::OpenUrl(url) => json!({ "action": "open_url", "url": url }),
                TextClick::OpenFile(path) => json!({ "action": "open_file", "path": path }),
                TextClick::RunCommand(cmd) => json!({ "action": "run_command", "command": cmd }),
                TextClick::SuggestCommand(cmd) => {
                    json!({ "action": "suggest_command", "command": cmd })
                }
                TextClick::ChangePage(page) => json!({ "action": "change_page", "page": page }),
                TextClick::CopyToClipboard(text) => {
                    json!({ "action": "copy_to_clipboard", "value": text })
                }
            };
            obj.insert("click_event".to_owned(), val);
        }
        if let Some(hover) = &self.hover {
            let val = match hover {
                TextHover::Text(text) => {
                    json!({ "action": "show_text", "value": text.to_json_value() })
                }
                TextHover::Item(item) => json!({ "action": "show_item", "id": item }),
                TextHover::Entity {
                    entity_type,
                    id,
                    name,
                } => {
                    let mut map = Map::new();
                    map.insert("action".to_owned(), Value::String("show_entity".to_owned()));
                    map.insert("id".to_owned(), Value::String(entity_type.clone()));
                    map.insert("uuid".to_owned(), Value::String(id.clone()));
                    if let Some(name) = name {
                        map.insert("name".to_owned(), name.to_json_value());
                    }
                    Value::Object(map)
                }
            };
            obj.insert("hover_event".to_owned(), val);
        }
        if !self.extra.is_empty() {
            obj.insert(
                "extra".to_owned(),
                Value::Array(self.extra.iter().map(Self::to_json_value).collect()),
            );
        }
        Value::Object(obj)
    }

    pub fn to_json(&self) -> String {
        self.to_json_value().to_string()
    }

    pub fn from_json(input: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(input).map_err(|err| err.to_string())?;
        Self::from_json_value(&value)
    }

    fn from_json_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::String(s) => Ok(Self::plain(s.clone())),
            Value::Bool(b) => Ok(Self::plain(b.to_string())),
            Value::Number(n) => Ok(Self::plain(n.to_string())),
            Value::Array(items) => {
                let mut iter = items.iter();
                let Some(first) = iter.next() else {
                    return Ok(Self::plain(String::new()));
                };
                let mut root = Self::from_json_value(first)?;
                for item in iter {
                    root.extra.push(Self::from_json_value(item)?);
                }
                Ok(root)
            }
            Value::Object(map) => {
                let content = if let Some(text) = map.get("text").and_then(Value::as_str) {
                    TextContent::Plain(text.to_owned())
                } else if let Some(key) = map.get("translate").and_then(Value::as_str) {
                    let args = map
                        .get("with")
                        .and_then(Value::as_array)
                        .map(|list| {
                            list.iter()
                                .map(Self::from_json_value)
                                .collect::<Result<Vec<_>, _>>()
                        })
                        .transpose()?
                        .unwrap_or_default();
                    TextContent::Translatable {
                        key: key.to_owned(),
                        args,
                    }
                } else if let Some(key) = map.get("keybind").and_then(Value::as_str) {
                    TextContent::Keybind(key.to_owned())
                } else if let Some(sel) = map.get("selector").and_then(Value::as_str) {
                    let separator = map
                        .get("separator")
                        .map(Self::from_json_value)
                        .transpose()?
                        .map(Box::new);
                    TextContent::Selector {
                        selector: sel.to_owned(),
                        separator,
                    }
                } else {
                    TextContent::Plain(String::new())
                };
                let mut out = Self {
                    content,
                    color: map.get("color").and_then(Value::as_str).map(str::to_owned),
                    shadow_color: map
                        .get("shadow_color")
                        .and_then(Value::as_i64)
                        .and_then(|v| i32::try_from(v).ok()),
                    bold: map.get("bold").and_then(Value::as_bool),
                    italic: map.get("italic").and_then(Value::as_bool),
                    underlined: map.get("underlined").and_then(Value::as_bool),
                    strikethrough: map.get("strikethrough").and_then(Value::as_bool),
                    obfuscated: map.get("obfuscated").and_then(Value::as_bool),
                    insertion: map
                        .get("insertion")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    font: map.get("font").and_then(Value::as_str).map(str::to_owned),
                    click: None,
                    hover: None,
                    extra: Vec::new(),
                };
                if let Some(extra) = map.get("extra").and_then(Value::as_array) {
                    for child in extra {
                        out.extra.push(Self::from_json_value(child)?);
                    }
                }
                Ok(out)
            }
            Value::Null => Err("null text component".to_owned()),
        }
    }

    pub fn from_legacy(input: &str, code_symbol: char) -> Self {
        let mut root = Self::plain(String::new());
        let mut chars = input.chars().peekable();
        let mut buf = String::new();
        let mut current_color: Option<String> = None;
        let mut bold = None;
        let mut italic = None;
        let mut underlined = None;
        let mut strikethrough = None;
        let mut obfuscated = None;

        let flush = |root: &mut Self,
                     buf: &mut String,
                     color: &Option<String>,
                     bold: Option<bool>,
                     italic: Option<bool>,
                     underlined: Option<bool>,
                     strikethrough: Option<bool>,
                     obfuscated: Option<bool>| {
            if buf.is_empty() {
                return;
            }
            let mut seg = Self::plain(std::mem::take(buf));
            seg.color.clone_from(color);
            seg.bold = bold;
            seg.italic = italic;
            seg.underlined = underlined;
            seg.strikethrough = strikethrough;
            seg.obfuscated = obfuscated;
            root.extra.push(seg);
        };

        while let Some(ch) = chars.next() {
            if ch == code_symbol
                && let Some(&next) = chars.peek()
                && let Some(kind) = legacy_code(next)
            {
                chars.next();
                flush(
                    &mut root,
                    &mut buf,
                    &current_color,
                    bold,
                    italic,
                    underlined,
                    strikethrough,
                    obfuscated,
                );
                match kind {
                    LegacyCode::Color(name) => {
                        current_color = Some(name.to_owned());
                        bold = None;
                        italic = None;
                        underlined = None;
                        strikethrough = None;
                        obfuscated = None;
                    }
                    LegacyCode::Obfuscated => obfuscated = Some(true),
                    LegacyCode::Bold => bold = Some(true),
                    LegacyCode::Strikethrough => strikethrough = Some(true),
                    LegacyCode::Underlined => underlined = Some(true),
                    LegacyCode::Italic => italic = Some(true),
                    LegacyCode::Reset => {
                        current_color = None;
                        bold = None;
                        italic = None;
                        underlined = None;
                        strikethrough = None;
                        obfuscated = None;
                    }
                }
                continue;
            }
            buf.push(ch);
        }
        flush(
            &mut root,
            &mut buf,
            &current_color,
            bold,
            italic,
            underlined,
            strikethrough,
            obfuscated,
        );
        if root.extra.len() == 1 {
            root.extra.pop().unwrap_or(root)
        } else {
            root
        }
    }

    pub fn plain_text(&self) -> String {
        plain_text(&self.to_nbt())
    }
}

enum LegacyCode {
    Color(&'static str),
    Obfuscated,
    Bold,
    Strikethrough,
    Underlined,
    Italic,
    Reset,
}

fn legacy_code(code: char) -> Option<LegacyCode> {
    Some(match code.to_ascii_lowercase() {
        '0' => LegacyCode::Color("black"),
        '1' => LegacyCode::Color("dark_blue"),
        '2' => LegacyCode::Color("dark_green"),
        '3' => LegacyCode::Color("dark_aqua"),
        '4' => LegacyCode::Color("dark_red"),
        '5' => LegacyCode::Color("dark_purple"),
        '6' => LegacyCode::Color("gold"),
        '7' => LegacyCode::Color("gray"),
        '8' => LegacyCode::Color("dark_gray"),
        '9' => LegacyCode::Color("blue"),
        'a' => LegacyCode::Color("green"),
        'b' => LegacyCode::Color("aqua"),
        'c' => LegacyCode::Color("red"),
        'd' => LegacyCode::Color("light_purple"),
        'e' => LegacyCode::Color("yellow"),
        'f' => LegacyCode::Color("white"),
        'k' => LegacyCode::Obfuscated,
        'l' => LegacyCode::Bold,
        'm' => LegacyCode::Strikethrough,
        'n' => LegacyCode::Underlined,
        'o' => LegacyCode::Italic,
        'r' => LegacyCode::Reset,
        _ => return None,
    })
}

fn named_color_str(color: NamedColor) -> &'static str {
    match color {
        NamedColor::Black => "black",
        NamedColor::DarkBlue => "dark_blue",
        NamedColor::DarkGreen => "dark_green",
        NamedColor::DarkAqua => "dark_aqua",
        NamedColor::DarkRed => "dark_red",
        NamedColor::DarkPurple => "dark_purple",
        NamedColor::Gold => "gold",
        NamedColor::Gray => "gray",
        NamedColor::DarkGray => "dark_gray",
        NamedColor::Blue => "blue",
        NamedColor::Green => "green",
        NamedColor::Aqua => "aqua",
        NamedColor::Red => "red",
        NamedColor::LightPurple => "light_purple",
        NamedColor::Yellow => "yellow",
        NamedColor::White => "white",
    }
}

pub(crate) fn rgb_hex(color: RgbColor) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

pub(crate) fn named_color_from_index(idx: u8) -> &'static str {
    match idx {
        0 => "black",
        1 => "dark_blue",
        2 => "dark_green",
        3 => "dark_aqua",
        4 => "dark_red",
        5 => "dark_purple",
        6 => "gold",
        7 => "gray",
        8 => "dark_gray",
        9 => "blue",
        10 => "green",
        11 => "aqua",
        12 => "red",
        13 => "light_purple",
        14 => "yellow",
        _ => "white",
    }
}

impl PluginState {
    pub fn push_text(&mut self, text: PluginText) -> Resource<TextComponent> {
        Resource::new_own(self.texts.insert(text))
    }

    pub fn take_text(&mut self, handle: Resource<TextComponent>) -> wasmtime::Result<PluginText> {
        self.texts
            .remove(handle.rep())
            .ok_or_else(|| wasmtime::format_err!("stale text-component handle"))
    }

    pub(crate) fn text_mut(
        &mut self,
        handle: &Resource<TextComponent>,
    ) -> wasmtime::Result<&mut PluginText> {
        self.texts
            .get_mut(handle.rep())
            .ok_or_else(|| wasmtime::format_err!("stale text-component handle"))
    }

    pub(crate) fn text_ref(
        &self,
        handle: &Resource<TextComponent>,
    ) -> wasmtime::Result<&PluginText> {
        self.texts
            .get(handle.rep())
            .ok_or_else(|| wasmtime::format_err!("stale text-component handle"))
    }
}

impl Host for PluginState {}

impl HostTextComponent for PluginState {
    fn text(&mut self, plain: String) -> wasmtime::Result<Resource<TextComponent>> {
        Ok(self.push_text(PluginText::plain(plain)))
    }

    fn translate(
        &mut self,
        key: String,
        with: Vec<Resource<TextComponent>>,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        let mut args = Vec::with_capacity(with.len());
        for child in with {
            args.push(self.take_text(child)?);
        }
        let mut component = PluginText::plain(String::new());
        component.content = TextContent::Translatable { key, args };
        Ok(self.push_text(component))
    }

    fn translate_cross(
        &mut self,
        java_key: String,
        _bedrock_key: String,
        with: Vec<Resource<TextComponent>>,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        self.translate(java_key, with)
    }

    fn entity_names(
        &mut self,
        selector: String,
        separator: Option<String>,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        let mut component = PluginText::plain(String::new());
        component.content = TextContent::Selector {
            selector,
            separator: separator.map(|s| Box::new(PluginText::plain(s))),
        };
        Ok(self.push_text(component))
    }

    fn keybind(&mut self, keybind: String) -> wasmtime::Result<Resource<TextComponent>> {
        let mut component = PluginText::plain(String::new());
        component.content = TextContent::Keybind(keybind);
        Ok(self.push_text(component))
    }

    fn custom(
        &mut self,
        namespace: String,
        key: String,
        _locale: String,
        with: Vec<Resource<TextComponent>>,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        let full_key = if namespace.is_empty() {
            key
        } else {
            format!("{namespace}.{key}")
        };
        self.translate(full_key, with)
    }

    fn from_legacy_string(&mut self, input: String) -> wasmtime::Result<Resource<TextComponent>> {
        Ok(self.push_text(PluginText::from_legacy(&input, '§')))
    }

    fn from_legacy_string_with_code(
        &mut self,
        input: String,
        code_symbol: char,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        Ok(self.push_text(PluginText::from_legacy(&input, code_symbol)))
    }

    fn from_json(
        &mut self,
        json_input: String,
    ) -> wasmtime::Result<Result<Resource<TextComponent>, String>> {
        Ok(PluginText::from_json(&json_input).map(|tc| self.push_text(tc)))
    }

    fn to_json(&mut self, self_: Resource<TextComponent>) -> wasmtime::Result<String> {
        Ok(self.text_ref(&self_)?.to_json())
    }

    fn add_child(
        &mut self,
        self_: Resource<TextComponent>,
        child: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let child_text = self.take_text(child)?;
        self.text_mut(&self_)?.extra.push(child_text);
        Ok(())
    }

    fn add_text(&mut self, self_: Resource<TextComponent>, text: String) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.extra.push(PluginText::plain(text));
        Ok(())
    }

    fn get_text(&mut self, self_: Resource<TextComponent>) -> wasmtime::Result<String> {
        Ok(self.text_ref(&self_)?.plain_text())
    }

    fn encode(&mut self, self_: Resource<TextComponent>) -> wasmtime::Result<Vec<u8>> {
        let nbt = self.text_ref(&self_)?.to_nbt();
        let mut bytes = Vec::new();
        calcite_nbt::write_any(Some(&nbt), &mut bytes);
        Ok(bytes)
    }

    fn to_pretty_console(&mut self, self_: Resource<TextComponent>) -> wasmtime::Result<String> {
        self.get_text(self_)
    }

    fn color_named(
        &mut self,
        self_: Resource<TextComponent>,
        color: NamedColor,
    ) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.color = Some(named_color_str(color).to_owned());
        Ok(())
    }

    fn color_rgb(
        &mut self,
        self_: Resource<TextComponent>,
        color: RgbColor,
    ) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.color = Some(rgb_hex(color));
        Ok(())
    }

    fn gradient_named(
        &mut self,
        self_: Resource<TextComponent>,
        colors: Vec<NamedColor>,
    ) -> wasmtime::Result<()> {
        if let Some(first) = colors.first().copied() {
            self.text_mut(&self_)?.color = Some(named_color_str(first).to_owned());
        }
        Ok(())
    }

    fn gradient(
        &mut self,
        self_: Resource<TextComponent>,
        colors: Vec<RgbColor>,
    ) -> wasmtime::Result<()> {
        if let Some(first) = colors.first().copied() {
            self.text_mut(&self_)?.color = Some(rgb_hex(first));
        }
        Ok(())
    }

    fn rainbow(&mut self, _self_: Resource<TextComponent>) -> wasmtime::Result<()> {
        Ok(())
    }

    fn bold(&mut self, self_: Resource<TextComponent>, value: bool) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.bold = Some(value);
        Ok(())
    }

    fn italic(&mut self, self_: Resource<TextComponent>, value: bool) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.italic = Some(value);
        Ok(())
    }

    fn underlined(&mut self, self_: Resource<TextComponent>, value: bool) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.underlined = Some(value);
        Ok(())
    }

    fn strikethrough(
        &mut self,
        self_: Resource<TextComponent>,
        value: bool,
    ) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.strikethrough = Some(value);
        Ok(())
    }

    fn obfuscated(&mut self, self_: Resource<TextComponent>, value: bool) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.obfuscated = Some(value);
        Ok(())
    }

    fn insertion(&mut self, self_: Resource<TextComponent>, text: String) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.insertion = Some(text);
        Ok(())
    }

    fn font(&mut self, self_: Resource<TextComponent>, font: String) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.font = Some(font);
        Ok(())
    }

    fn shadow_color(
        &mut self,
        self_: Resource<TextComponent>,
        color: ArgbColor,
    ) -> wasmtime::Result<()> {
        let argb = ((u32::from(color.a) << 24)
            | (u32::from(color.r) << 16)
            | (u32::from(color.g) << 8)
            | u32::from(color.b)) as i32;
        self.text_mut(&self_)?.shadow_color = Some(argb);
        Ok(())
    }

    fn click_open_url(
        &mut self,
        self_: Resource<TextComponent>,
        url: String,
    ) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.click = Some(TextClick::OpenUrl(url));
        Ok(())
    }

    fn click_open_file(
        &mut self,
        self_: Resource<TextComponent>,
        path: String,
    ) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.click = Some(TextClick::OpenFile(path));
        Ok(())
    }

    fn click_run_command(
        &mut self,
        self_: Resource<TextComponent>,
        command: String,
    ) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.click = Some(TextClick::RunCommand(command));
        Ok(())
    }

    fn click_suggest_command(
        &mut self,
        self_: Resource<TextComponent>,
        command: String,
    ) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.click = Some(TextClick::SuggestCommand(command));
        Ok(())
    }

    fn click_change_page(
        &mut self,
        self_: Resource<TextComponent>,
        page: u32,
    ) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.click = Some(TextClick::ChangePage(page));
        Ok(())
    }

    fn click_copy_to_clipboard(
        &mut self,
        self_: Resource<TextComponent>,
        text: String,
    ) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.click = Some(TextClick::CopyToClipboard(text));
        Ok(())
    }

    fn hover_show_text(
        &mut self,
        self_: Resource<TextComponent>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let inner = self.take_text(text)?;
        self.text_mut(&self_)?.hover = Some(TextHover::Text(Box::new(inner)));
        Ok(())
    }

    fn hover_show_item(
        &mut self,
        self_: Resource<TextComponent>,
        item: String,
    ) -> wasmtime::Result<()> {
        self.text_mut(&self_)?.hover = Some(TextHover::Item(item));
        Ok(())
    }

    fn hover_show_entity(
        &mut self,
        self_: Resource<TextComponent>,
        entity_type: String,
        id: String,
        name: Option<Resource<TextComponent>>,
    ) -> wasmtime::Result<()> {
        let inner = name.map(|h| self.take_text(h)).transpose()?.map(Box::new);
        self.text_mut(&self_)?.hover = Some(TextHover::Entity {
            entity_type,
            id,
            name: inner,
        });
        Ok(())
    }

    fn drop(&mut self, rep: Resource<TextComponent>) -> wasmtime::Result<()> {
        self.texts.remove(rep.rep());
        Ok(())
    }
}
