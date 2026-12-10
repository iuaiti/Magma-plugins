use super::Game;
use super::packs::{Pack, hash_set_order};
use crate::system_report::SystemReport;

const WORLD_GENERATION: &str = "Stable";
const MODDED: &str = "Very likely; Server jar signature invalidated";
const SERVER_TYPE: &str = "Dedicated Server";
const GAME_TEST_SERVER_TYPE: &str = "Game test server";

impl Game {
    pub fn system_report(&self) -> SystemReport {
        let mut report = SystemReport::new();
        let players: Vec<String> = self.in_game().map(|(_, player)| player.debug_info(&self.shared)).collect();
        let selected: Vec<String> = self.packs.repository.selected().into_iter().map(Pack::listed).collect();
        let available: Vec<String> = self.packs.repository.available().map(Pack::listed).collect();
        report.set("Server Running", "true");
        report.set("All players", format!("{} / {}; {}", players.len(), self.shared.properties.max_players, players.join(", ")));
        report.set("Active Data Packs", selected.join(", "));
        report.set("Available Data Packs", available.join(", "));
        report.set("Enabled Feature Flags", hash_set_order(&self.packs.features.names()).join(", "));
        report.set("World Generation", WORLD_GENERATION);
        report.set("World Seed", self.shared.world.seed.to_string());
        report.set("Suppressed Exceptions", "");
        if self.is_headless() {
            report.set("Type", GAME_TEST_SERVER_TYPE);
        } else {
            report.set("Is Modded", MODDED);
            report.set("Type", SERVER_TYPE);
        }
        report
    }
}
