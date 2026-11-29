use crate::{Channel, Id};

/// Which device-local shortcut list a channel belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shortcut {
	Pinned,
	Favorite,
	/// Hidden from the sidebar and listed under its Archive entry. Not a roster.
	Archived,
}

/// Outcome of one shortcut write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreferenceEdit {
	Unchanged,
	Changed,
	CapacityReached,
}

/// Device-local channel navigation preferences, isolated by account; never synchronized to Discord.
/// At most 256 IDs (2 KiB of ID payload) across all lists.
/// Vec order is display order: index 0 is shown first, and a new entry goes to the front.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ChannelPreferences {
	pub favorites: Vec<Id>,
	pub pinned: Vec<Id>,
	pub collapsed_categories: Vec<Id>,
	/// Archived DMs and channels, hidden from the sidebar until unarchived. Shares the 256-ID cap.
	pub archived: Vec<Id>,
	/// Last opened channel per server, oldest first; bounded separately from the lists above.
	pub last_channels: Vec<(Id, Id)>,
	/// Interface tweaks the user enabled directly, stored as snake_case names. Unknown names
	/// are ignored when the UI reads them. Bounded at 32 names of at most 64 bytes each.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub user_tweaks: Vec<String>,
}

impl ChannelPreferences {
	pub const MAX_ENTRIES: usize = 256;
	pub const MAX_JSON_BYTES: usize = 8192;
	/// Keeps the worst case (256 list IDs plus these pairs of 20-digit IDs) under the JSON cap.
	pub const MAX_LAST_CHANNELS: usize = 32;
	pub const MAX_USER_TWEAKS: usize = 32;

	pub fn is_valid(&self) -> bool {
		// ponytail: duplicate scans are capped at 256 IDs; use a set if this limit grows.
		self.favorites
			.len()
			.saturating_add(self.pinned.len())
			.saturating_add(self.collapsed_categories.len())
			.saturating_add(self.archived.len())
			<= Self::MAX_ENTRIES
			&& self
				.favorites
				.capacity()
				.saturating_add(self.pinned.capacity())
				.saturating_add(self.collapsed_categories.capacity())
				.saturating_add(self.archived.capacity())
				<= Self::MAX_ENTRIES * 3
			&& self.last_channels.capacity() <= Self::MAX_LAST_CHANNELS * 2
			&& self.user_tweaks.len() <= Self::MAX_USER_TWEAKS
			&& self.user_tweaks.iter().all(|s| s.len() <= 64)
			&& self
				.last_channels
				.iter()
				.enumerate()
				.all(|(index, (guild, channel))| {
					guild.0 != 0
						&& channel.0 != 0 && !self.last_channels[..index]
						.iter()
						.any(|(id, _)| id == guild)
				}) && [
			&self.favorites,
			&self.pinned,
			&self.collapsed_categories,
			&self.archived,
		]
		.into_iter()
		.all(|ids| {
			ids.iter()
				.enumerate()
				.all(|(index, id)| id.0 != 0 && !ids[..index].contains(id))
		})
	}

	fn list(&self, kind: Shortcut) -> &Vec<Id> {
		match kind {
			Shortcut::Pinned => &self.pinned,
			Shortcut::Favorite => &self.favorites,
			Shortcut::Archived => &self.archived,
		}
	}

	/// Display-ordered ids of one list.
	pub fn ids(&self, kind: Shortcut) -> &[Id] {
		self.list(kind)
	}

	pub fn contains(&self, kind: Shortcut, channel: Id) -> bool {
		self.list(kind).contains(&channel)
	}

	/// Home pins are 1:1 and group DMs only.
	pub fn can_pin(channel: &Channel) -> bool {
		channel.id.0 != 0 && channel.guild.is_none() && matches!(channel.kind, 1 | 3)
	}

	/// Server favorites are guild channels that are not categories.
	pub fn can_favorite(channel: &Channel) -> bool {
		channel.id.0 != 0 && channel.guild.is_some() && channel.kind != 4
	}

	/// Any DM, group DM or non-category server channel can be archived.
	pub fn can_archive(channel: &Channel) -> bool {
		channel.id.0 != 0
			&& if channel.guild.is_some() {
				!matches!(channel.kind, 4 | 10..=12)
			} else {
				matches!(channel.kind, 1 | 3)
			}
	}

	/// Idempotent. Turning a shortcut on inserts it at the front of its list.
	pub fn set(&mut self, kind: Shortcut, channel: Id, on: bool) -> PreferenceEdit {
		if channel.0 == 0 || !self.is_valid() || self.contains(kind, channel) == on {
			return PreferenceEdit::Unchanged;
		}
		let full = self.favorites.len()
			+ self.pinned.len()
			+ self.collapsed_categories.len()
			+ self.archived.len()
			== Self::MAX_ENTRIES;
		let ids = match kind {
			Shortcut::Pinned => &mut self.pinned,
			Shortcut::Favorite => &mut self.favorites,
			Shortcut::Archived => &mut self.archived,
		};
		if on {
			if full {
				return PreferenceEdit::CapacityReached;
			}
			ids.insert(0, channel);
		} else {
			ids.retain(|id| *id != channel);
		}
		PreferenceEdit::Changed
	}

	/// Moves an existing pin before or after another pin in display order.
	pub fn reorder_pinned(&mut self, source: Id, target: Id, after: bool) -> bool {
		let (Some(source), Some(target)) = (
			self.pinned.iter().position(|id| *id == source),
			self.pinned.iter().position(|id| *id == target),
		) else {
			return false;
		};
		if source == target {
			return false;
		}
		let destination = target + usize::from(after) - usize::from(source < target);
		match source.cmp(&destination) {
			std::cmp::Ordering::Less => self.pinned[source..=destination].rotate_left(1),
			std::cmp::Ordering::Greater => self.pinned[destination..=source].rotate_right(1),
			std::cmp::Ordering::Equal => return false,
		}
		true
	}

	pub fn category_collapsed(&self, category: Id) -> bool {
		self.collapsed_categories.contains(&category)
	}

	pub fn set_category_collapsed(&mut self, category: Id, collapsed: bool) -> PreferenceEdit {
		if category.0 == 0 || !self.is_valid() || self.category_collapsed(category) == collapsed {
			return PreferenceEdit::Unchanged;
		}
		if collapsed {
			if self.favorites.len()
				+ self.pinned.len()
				+ self.collapsed_categories.len()
				+ self.archived.len()
				== Self::MAX_ENTRIES
			{
				return PreferenceEdit::CapacityReached;
			}
			self.collapsed_categories.push(category);
		} else {
			self.collapsed_categories.retain(|id| *id != category);
		}
		PreferenceEdit::Changed
	}

	/// Records the channel a server reopens to; returns whether anything changed.
	pub fn remember_channel(&mut self, guild: Id, channel: Id) -> bool {
		if guild.0 == 0 || channel.0 == 0 || self.last_channels.last() == Some(&(guild, channel)) {
			return false;
		}
		self.last_channels.retain(|(id, _)| *id != guild);
		if self.last_channels.len() >= Self::MAX_LAST_CHANNELS {
			self.last_channels.remove(0);
		}
		self.last_channels.push((guild, channel));
		true
	}

	/// Drops a confirmed-deleted channel from every local navigation list.
	pub fn forget(&mut self, channel: Id) -> bool {
		let count = |value: &Self| {
			value.favorites.len()
				+ value.pinned.len()
				+ value.collapsed_categories.len()
				+ value.archived.len()
				+ value.last_channels.len()
		};
		let before = count(self);
		self.favorites.retain(|id| *id != channel);
		self.pinned.retain(|id| *id != channel);
		self.collapsed_categories.retain(|id| *id != channel);
		self.archived.retain(|id| *id != channel);
		self.last_channels.retain(|(_, id)| *id != channel);
		before != count(self)
	}
}
