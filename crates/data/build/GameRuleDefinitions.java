import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.lang.reflect.Field;
import java.util.Optional;
import net.minecraft.advancements.predicates.MinMaxBounds;
import net.minecraft.commands.arguments.IntegerArgument;
import net.minecraft.commands.arguments.SerializableArgument;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.level.gamerules.GameRule;
import net.minecraft.world.level.gamerules.GameRuleType;

public class GameRuleDefinitions {
    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        JsonArray rules = new JsonArray();
        for (int id = 0; id < BuiltInRegistries.GAME_RULE.size(); id++) {
            GameRule<?> rule = BuiltInRegistries.GAME_RULE.byId(id);
            JsonObject entry = new JsonObject();
            entry.addProperty("id", rule.id());
            entry.addProperty("enabled", rule.isEnabled(FeatureFlags.DEFAULT_FLAGS));
            JsonArray features = new JsonArray();
            FeatureFlags.REGISTRY.toNames(rule.requiredFeatures()).forEach(name -> features.add(name.toString()));
            entry.add("features", features);
            if (rule.gameRuleType() == GameRuleType.BOOL) {
                entry.addProperty("type", "bool");
                entry.addProperty("default", (Boolean) rule.defaultValue());
            } else if (rule.gameRuleType() == GameRuleType.INT) {
                Field field = IntegerArgument.class.getDeclaredField("bounds");
                field.setAccessible(true);
                MinMaxBounds.Bounds<?> bounds = (MinMaxBounds.Bounds<?>) field.get((IntegerArgument) SerializableArgument.unwrapOrThrow(rule.argument()));
                entry.addProperty("type", "int");
                entry.addProperty("default", (Integer) rule.defaultValue());
                bound(entry, "min", bounds.min());
                bound(entry, "max", bounds.max());
            } else {
                throw new IllegalStateException(rule.id() + " has an unknown type " + rule.gameRuleType());
            }
            rules.add(entry);
        }
        Files.writeString(Path.of(args[0]), rules.toString());
    }

    private static void bound(JsonObject entry, String key, Optional<?> value) {
        value.ifPresent(present -> entry.addProperty(key, (Integer) present));
    }
}
