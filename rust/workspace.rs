//! Saved output assignments and physical desktop geometry.
use crate::{
    display::Screen,
    store::{self, Store},
    wall::Wall,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Role {
    #[default]
    Off,
    Mirror,
    Separate,
    Span,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Options {
    pub interval: u32,
    pub bezel: [u32; 2],
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Workspace {
    #[serde(default)]
    pub options: Options,
    pub main: Wall,
    pub roles: BTreeMap<String, Role>,
    pub grids: BTreeMap<String, Wall>,
}

impl Workspace {
    pub fn validate(&self) -> io::Result<()> {
        store::validate(&self.main)?;
        if !matches!(self.options.interval, 0 | 3..=120)
            || self.options.bezel.iter().any(|&v| v > 500)
        {
            return Err(io::Error::other(
                "Invalid workspace timing or frame spacing.",
            ));
        }
        if self.roles.len() > 16
            || self.roles.is_empty()
            || self.roles.iter().any(|(key, role)| {
                key.is_empty()
                    || *role == Role::Off
                    || (*role == Role::Separate) != self.grids.contains_key(key)
            })
            || self.grids.keys().any(|k| !self.roles.contains_key(k))
            || self.roles.values().filter(|&&r| r == Role::Span).count() == 1
        {
            return Err(io::Error::other(
                "Assign at least one display. A span needs two or more displays.",
            ));
        }
        for wall in self.grids.values() {
            store::validate(wall)?;
        }
        Ok(())
    }
}

impl Store {
    pub fn startup(&self) -> io::Result<Option<String>> {
        match store::read(&self.0.join("startup.json")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            result => result,
        }
    }

    pub fn set_startup(&self, name: Option<&str>) -> io::Result<()> {
        if let Some(name) = name {
            self.workspaces()?
                .get(name)
                .ok_or_else(|| io::Error::other("Save the workspace first."))?
                .validate()?;
        }
        store::write(&self.0.join("startup.json"), &name)
    }

    pub fn workspaces(&self) -> io::Result<BTreeMap<String, Workspace>> {
        match store::read(&self.0.join("workspaces.json")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            result => result,
        }
    }

    pub fn save_workspace(
        &self,
        name: &str,
        workspace: Option<Workspace>,
        existing: bool,
    ) -> io::Result<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 {
            return Err(io::Error::other(
                "Enter a workspace name of up to 80 characters.",
            ));
        }
        fs::create_dir_all(&self.0)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.0.join("workspaces.lock"))?;
        lock.lock()?;
        let mut saved = self.workspaces()?;
        if existing != saved.contains_key(name) {
            return Err(io::Error::other(
                "The workspace list changed. Refresh the list and check the name.",
            ));
        }
        if let Some(w) = workspace {
            w.validate()?;
            saved.insert(name.to_owned(), w);
        } else {
            if self.startup()?.as_deref() == Some(name) {
                self.set_startup(None)?;
            }
            saved.remove(name);
        }
        store::write(&self.0.join("workspaces.json"), &saved)
    }
}

#[derive(Clone, Debug)]
pub struct Output {
    pub screen: Screen,
    pub role: Role,
    // Source rectangle in physical pixels relative to the output origin.
    pub origin: [f32; 2],
    pub size: [f32; 2],
}

pub fn plan(
    screens: &[Screen],
    roles: &BTreeMap<String, Role>,
    bezel: [u32; 2],
) -> io::Result<Vec<Output>> {
    let mut origins = HashSet::new();
    let mut outputs = Vec::new();
    let mut spans = 0;
    for (key, role) in roles {
        if *role == Role::Off {
            continue;
        }
        let s = screens.iter().find(|s| &s.key == key).ok_or_else(|| {
            io::Error::other("A workspace display is missing. Reconnect or reassign it.")
        })?;
        if s.width == 0
            || s.height == 0
            || !origins.insert((s.x, s.y))
            || screens
                .iter()
                .any(|other| other.key != s.key && (other.x, other.y) == (s.x, s.y))
        {
            return Err(io::Error::other(
                "Use Extend in Windows display settings to address each screen separately.",
            ));
        }
        if *role == Role::Span {
            spans += 1;
        }
        outputs.push(Output {
            screen: s.clone(),
            role: *role,
            origin: [0., 0.],
            size: [s.width as f32, s.height as f32],
        });
    }
    if outputs.is_empty() || spans == 1 {
        return Err(io::Error::other(
            "Assign at least one display. A span needs two or more displays.",
        ));
    }
    for (axis, gap) in bezel.into_iter().enumerate() {
        // Count complete, non-overlapping columns or rows before each screen.
        // A small vertical offset between neighbours does not add a row.
        let mut spans: Vec<_> = outputs
            .iter_mut()
            .filter(|o| o.role == Role::Span)
            .collect();
        let start = |s: &Screen| i64::from(if axis == 0 { s.x } else { s.y });
        spans.sort_by_key(|o| start(&o.screen));
        let Some(first) = spans.first() else {
            break;
        };
        let left = start(&first.screen);
        let mut ends = Vec::<(i64, i64)>::new();
        let mut extent = 0;
        for o in &mut spans {
            let x = start(&o.screen);
            let width = o.size[axis] as i64;
            let offset = ends
                .iter()
                .filter(|(end, _)| *end <= x)
                .map(|(_, previous)| previous + i64::from(gap))
                .max()
                .unwrap_or(0);
            ends.push((x + width, offset));
            let relative = x - left + offset;
            o.origin[axis] = -(relative as f32);
            extent = extent.max(relative + width);
        }
        for o in spans {
            o.size[axis] = extent as f32;
        }
    }
    Ok(outputs)
}

#[cfg(test)]
pub(crate) fn screen(id: &str, x: i32, y: i32) -> Screen {
    Screen {
        key: id.into(),
        x,
        y,
        width: 1920,
        height: 1080,
        hz: 60.,
        wireless: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_spacing_counts_each_column_and_row_once() {
        let screens = [
            screen("a", -1920, 0),
            screen("b", 0, 0),
            screen("c", 1920, 0),
            screen("d", 0, 1080),
        ];
        let roles = screens
            .iter()
            .map(|s| (s.key.clone(), Role::Span))
            .collect();
        let p = plan(&screens, &roles, [20, 10]).unwrap();
        assert_eq!(p[2].origin, [-3880., 0.]);
        assert_eq!(p[3].origin, [-1940., -1090.]);
        assert!(p.iter().all(|o| o.size == [5800., 2170.]));
    }

    #[test]
    fn span_preserves_physical_offsets_and_excludes_other_grids() {
        let screens = [
            screen("a", -1920, -97),
            screen("b", 0, 0),
            screen("c", 1920, 0),
            screen("d", 0, 1080),
        ];
        let roles = BTreeMap::from([
            ("a".into(), Role::Span),
            ("b".into(), Role::Span),
            ("c".into(), Role::Separate),
            ("d".into(), Role::Mirror),
        ]);
        let p = plan(&screens, &roles, [0, 0]).unwrap();
        assert_eq!(p[0].origin, [0., 0.]);
        assert_eq!(p[1].origin, [-1920., -97.]);
        assert_eq!(p[0].size, [3840., 1177.]);
        assert_eq!(p[2].size, [1920., 1080.]);
        assert_eq!(p[3].origin, [0., 0.]);
        let compensated = plan(&screens, &roles, [45, 20]).unwrap();
        assert_eq!(compensated[1].origin, [-1965., -97.]);
        assert_eq!(compensated[0].size, [3885., 1177.]);
        assert_eq!(compensated[3].size, [1920., 1080.]);
    }

    #[test]
    fn refuse_missing_or_cloned_screens_and_incomplete_spans() {
        let screens = [screen("a", 0, 0), screen("b", 0, 0)];
        let mut roles = BTreeMap::from([("a".into(), Role::Mirror)]);
        assert!(plan(&screens, &roles, [0, 0]).is_err());
        assert!(plan(&screens[1..], &roles, [0, 0]).is_err());
        roles.insert("a".into(), Role::Span);
        assert!(plan(&screens[..1], &roles, [0, 0]).is_err());
    }
}
