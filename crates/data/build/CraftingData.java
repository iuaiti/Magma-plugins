import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.item.BannerItem;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.item.component.FireworkExplosion;
import net.minecraft.util.CommonColors;
import java.util.List;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStackTemplate;

public class CraftingData {
    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        JsonArray remainders = new JsonArray();
        for (Item item : BuiltInRegistries.ITEM) {
            ItemStackTemplate remainder = item.getCraftingRemainder();
            if (remainder == null) {
                continue;
            }
            JsonObject entry = new JsonObject();
            entry.addProperty("item", BuiltInRegistries.ITEM.getKey(item).toString());
            entry.addProperty("remainder", remainder.item().unwrapKey().orElseThrow().identifier().toString());
            entry.addProperty("count", remainder.count());
            entry.addProperty("plain", remainder.components().isEmpty());
            remainders.add(entry);
        }
        JsonArray dyes = new JsonArray();
        JsonArray fireworks = new JsonArray();
        List<Integer> tints = CommonColors.TEXTURE_TINT_COLORS.asList();
        List<Integer> fireworkTints = FireworkExplosion.DEFAULT_COLOR_TINTS.asList();
        for (int id = 0; id < DyeColor.values().length; id++) {
            dyes.add(tints.get(id));
            fireworks.add(fireworkTints.get(id));
        }
        JsonArray banners = new JsonArray();
        for (Item item : BuiltInRegistries.ITEM) {
            if (item instanceof BannerItem banner) {
                JsonObject entry = new JsonObject();
                entry.addProperty("item", BuiltInRegistries.ITEM.getKey(item).toString());
                entry.addProperty("color", banner.getColor().getId());
                banners.add(entry);
            }
        }
        JsonObject out = new JsonObject();
        out.add("remainders", remainders);
        out.add("dyes", dyes);
        out.add("fireworks", fireworks);
        out.add("banners", banners);
        Files.writeString(Path.of(args[0]), out.toString());
    }
}
