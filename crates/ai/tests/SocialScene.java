import com.google.common.collect.ImmutableList;
import com.mojang.datafixers.util.Pair;
import it.unimi.dsi.fastutil.objects.Object2BooleanOpenHashMap;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.function.Predicate;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.GlobalPos;
import net.minecraft.core.Holder;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.dedicated.DedicatedServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.util.RandomSource;
import net.minecraft.util.debug.LevelDebugSynchronizers;
import net.minecraft.world.SimpleContainer;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.AgeableMob;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.ai.Brain;
import net.minecraft.world.entity.ai.behavior.Behavior;
import net.minecraft.world.entity.ai.behavior.BehaviorControl;
import net.minecraft.world.entity.ai.behavior.EntityTracker;
import net.minecraft.world.entity.ai.behavior.GateBehavior;
import net.minecraft.world.entity.ai.behavior.GiveGiftToHero;
import net.minecraft.world.entity.ai.behavior.InteractWith;
import net.minecraft.world.entity.ai.behavior.LookAndFollowTradingPlayerSink;
import net.minecraft.world.entity.ai.behavior.PlayTagWithOtherKids;
import net.minecraft.world.entity.ai.behavior.PositionTracker;
import net.minecraft.world.entity.ai.behavior.ReactToBell;
import net.minecraft.world.entity.ai.behavior.RingBell;
import net.minecraft.world.entity.ai.behavior.SetLookAndInteract;
import net.minecraft.world.entity.ai.behavior.ShowTradesToPlayer;
import net.minecraft.world.entity.ai.behavior.SocializeAtBell;
import net.minecraft.world.entity.ai.behavior.TradeWithVillager;
import net.minecraft.world.entity.ai.behavior.VillagerGoalPackages;
import net.minecraft.world.entity.ai.behavior.VillagerMakeLove;
import net.minecraft.world.entity.ai.memory.MemoryModuleType;
import net.minecraft.world.entity.ai.memory.MemoryStatus;
import net.minecraft.world.entity.ai.memory.NearestVisibleLivingEntities;
import net.minecraft.world.entity.ai.memory.WalkTarget;
import net.minecraft.world.entity.animal.feline.Cat;
import net.minecraft.world.entity.npc.villager.AbstractVillager;
import net.minecraft.world.entity.npc.villager.Villager;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.schedule.Activity;
import net.minecraft.world.food.VillagerFood;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.trading.ItemCost;
import net.minecraft.world.item.trading.MerchantOffer;
import net.minecraft.world.item.trading.MerchantOffers;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.phys.Vec3;

final class SocialScene {
    static ItemStack stack(RandomSource script) {
        Item item = VillagerSocialParity.ITEMS[script.nextInt(VillagerSocialParity.ITEMS.length)];
        return item == Items.AIR ? ItemStack.EMPTY : new ItemStack(item, 1 + script.nextInt(40));
    }

    static Item item(RandomSource script) {
        return VillagerSocialParity.ITEMS[1 + script.nextInt(VillagerSocialParity.ITEMS.length - 1)];
    }

    static MerchantOffers offers(RandomSource script) {
        MerchantOffers offers = new MerchantOffers();
        int count = script.nextInt(4);
        for (int index = 0; index < count; index++) {
            ItemCost costA = new ItemCost(item(script));
            Optional<ItemCost> costB = script.nextInt(3) == 0 ? Optional.of(new ItemCost(item(script))) : Optional.empty();
            MerchantOffer offer = new MerchantOffer(costA, costB, new ItemStack(item(script)), 4, 1, 0.05F);
            if (script.nextInt(4) == 0) {
                offer.setToOutOfStock();
            }
            offers.add(offer);
        }
        return offers;
    }

    static void change(RandomSource script, MobShell.Shell level, Townie body, List<Townie> neighbours, List<Watcher> players, Cat cat, Map<Integer, LivingEntity> byId, Set<Integer> sight, boolean calm) {
        Brain<?> brain = body.getBrain();
        if (calm && script.nextInt(48) != 0) {
            if (script.nextInt(40) == 0) {
                brain.eraseMemory(MemoryModuleType.WALK_TARGET);
            }
            return;
        }
        switch (script.nextInt(24)) {
            case 0, 1 -> {
                if (!calm) {
                    MobShell.place(body, VillagerSocialParity.around(script, 3) + 0.5 + VillagerSocialParity.around(script, 1) * 0.25, 0.0, VillagerSocialParity.around(script, 3) + 0.5 + VillagerSocialParity.around(script, 1) * 0.25, 0.6F, 1.95F);
                }
            }
            case 2 -> {
                if (calm) {
                    return;
                }
                Townie neighbour = neighbours.get(script.nextInt(VillagerSocialParity.NEIGHBOURS));
                MobShell.place(neighbour, body.getX() + VillagerSocialParity.around(script, 4) * 0.75, 0.0, body.getZ() + VillagerSocialParity.around(script, 4) * 0.75, 0.6F, 1.95F);
            }
            case 3 -> {
                int which = script.nextInt(VillagerSocialParity.PLAYERS + 1);
                double x = body.getX() + VillagerSocialParity.around(script, 5) * 0.75;
                double z = body.getZ() + VillagerSocialParity.around(script, 5) * 0.75;
                if (which == VillagerSocialParity.PLAYERS) {
                    MobShell.place(cat, x, 0.0, z, 0.6F, 0.7F);
                } else {
                    players.get(which).moveTo(x, 0.0, z);
                }
            }
            case 4 -> {
                List<LivingEntity> nearby = new ArrayList<>();
                for (int id : VillagerSocialParity.SEEN) {
                    if (script.nextInt(4) != 0) {
                        nearby.add(script.nextInt(nearby.size() + 1), byId.get(id));
                    }
                }
                if (nearby.isEmpty() && script.nextBoolean()) {
                    brain.eraseMemory(MemoryModuleType.NEAREST_VISIBLE_LIVING_ENTITIES);
                } else {
                    brain.setMemory(MemoryModuleType.NEAREST_VISIBLE_LIVING_ENTITIES, VillagerSocialParity.visible(nearby, sight));
                }
            }
            case 5 -> {
                int id = VillagerSocialParity.SEEN[script.nextInt(VillagerSocialParity.SEEN.length)];
                if (!sight.remove(id)) {
                    sight.add(id);
                }
            }
            case 6 -> {
                List<LivingEntity> babies = new ArrayList<>();
                for (Townie neighbour : neighbours) {
                    if (script.nextBoolean()) {
                        babies.add(neighbour);
                    }
                }
                brain.setMemory(MemoryModuleType.VISIBLE_VILLAGER_BABIES, babies);
            }
            case 7 -> {
                int roll = script.nextInt(3);
                if (roll == VillagerSocialParity.PLAYERS) {
                    brain.eraseMemory(MemoryModuleType.NEAREST_VISIBLE_PLAYER);
                } else {
                    brain.setMemory(MemoryModuleType.NEAREST_VISIBLE_PLAYER, (Player) players.get(roll));
                }
            }
            case 8 -> {
                body.baby = script.nextInt(4) == 0;
                body.alive = script.nextInt(10) != 0;
                body.sleeping = script.nextInt(6) == 0;
            }
            case 9 -> {
                Townie neighbour = neighbours.get(script.nextInt(VillagerSocialParity.NEIGHBOURS));
                neighbour.baby = script.nextInt(3) == 0;
                neighbour.alive = script.nextInt(8) != 0;
                neighbour.sleeping = script.nextInt(6) == 0;
                neighbour.profession = script.nextInt(Townie.professions.size());
            }
            case 10 -> body.profession = script.nextInt(Townie.professions.size());
            case 11 -> {
                int who = script.nextInt(VillagerSocialParity.NEIGHBOURS + 2);
                Townie townie = who >= VillagerSocialParity.NEIGHBOURS ? body : neighbours.get(who);
                townie.getInventory().setItem(script.nextInt(8), stack(script));
            }
            case 12 -> {
                int who = script.nextInt(VillagerSocialParity.NEIGHBOURS + 1);
                Townie townie = who == VillagerSocialParity.NEIGHBOURS ? body : neighbours.get(who);
                MobShell.set(townie, Villager.class, "foodLevel", script.nextInt(16));
            }
            case 13 -> {
                Townie neighbour = neighbours.get(script.nextInt(VillagerSocialParity.NEIGHBOURS));
                int roll = script.nextInt(VillagerSocialParity.NEIGHBOURS + 1);
                if (roll == VillagerSocialParity.NEIGHBOURS) {
                    neighbour.getBrain().eraseMemory(MemoryModuleType.INTERACTION_TARGET);
                } else {
                    neighbour.getBrain().setMemory(MemoryModuleType.INTERACTION_TARGET, neighbours.get(roll));
                }
            }
            case 14 -> {
                boolean breed = script.nextBoolean();
                int roll = script.nextInt(VillagerSocialParity.SEEN.length + 2);
                MemoryModuleType<?> memory = breed ? MemoryModuleType.BREED_TARGET : MemoryModuleType.INTERACTION_TARGET;
                if (roll >= VillagerSocialParity.SEEN.length) {
                    brain.eraseMemory(memory);
                } else if (breed) {
                    brain.setMemory(MemoryModuleType.BREED_TARGET, neighbours.get(roll % VillagerSocialParity.NEIGHBOURS));
                } else {
                    brain.setMemory(MemoryModuleType.INTERACTION_TARGET, byId.get(VillagerSocialParity.SEEN[roll]));
                }
            }
            case 15 -> {
                if (script.nextInt(4) == 0) {
                    brain.eraseMemory(MemoryModuleType.MEETING_POINT);
                } else {
                    BlockPos pos = new BlockPos(body.getBlockX() + VillagerSocialParity.around(script, 3), 0, body.getBlockZ() + VillagerSocialParity.around(script, 3));
                    brain.setMemory(MemoryModuleType.MEETING_POINT, GlobalPos.of(script.nextInt(10) == 0 ? Level.NETHER : Level.OVERWORLD, pos));
                }
            }
            case 16 -> {
                BlockPos pos = new BlockPos(body.getBlockX() + VillagerSocialParity.around(script, 3), 0, body.getBlockZ() + VillagerSocialParity.around(script, 3));
                if (script.nextInt(3) == 0) {
                    level.placed.remove(pos.asLong());
                } else {
                    level.placed.put(pos.asLong(), Blocks.BELL.defaultBlockState());
                }
            }
            case 17 -> {
                if (script.nextInt(3) == 0) {
                    brain.useDefaultActivity();
                } else if (script.nextBoolean()) {
                    brain.eraseMemory(MemoryModuleType.HEARD_BELL_TIME);
                } else {
                    brain.setMemory(MemoryModuleType.HEARD_BELL_TIME, level.time);
                }
            }
            case 18 -> body.offers = offers(script);
            case 19 -> {
                Watcher player = players.get(script.nextInt(VillagerSocialParity.PLAYERS));
                if (script.nextBoolean()) {
                    Item item = VillagerSocialParity.ITEMS[script.nextInt(VillagerSocialParity.ITEMS.length)];
                    player.main = item == Items.AIR ? ItemStack.EMPTY : new ItemStack(item);
                } else {
                    player.hero = script.nextInt(3) != 0;
                    player.alive = script.nextInt(8) != 0;
                }
            }
            case 20 -> {
                int roll = script.nextInt(VillagerSocialParity.PLAYERS + 1);
                MobShell.set(body, AbstractVillager.class, "tradingPlayer", roll == VillagerSocialParity.PLAYERS ? null : players.get(roll));
                body.inWater = script.nextInt(6) == 0;
                MobShell.set(body, LivingEntity.class, "hurtTime", script.nextInt(6) == 0 ? 5 : 0);
            }
            case 21 -> {
                if (!level.pois.records.isEmpty() && script.nextInt(3) == 0) {
                    level.pois.records.remove(script.nextInt(level.pois.records.size()));
                } else {
                    level.pois.add(new BlockPos(body.getBlockX() + VillagerSocialParity.around(script, 8), 0, body.getBlockZ() + VillagerSocialParity.around(script, 8)), 0, script.nextInt(3) == 0);
                }
            }
            case 22 -> {
                if (script.nextBoolean()) {
                    brain.eraseMemory(MemoryModuleType.WALK_TARGET);
                } else {
                    brain.eraseMemory(MemoryModuleType.LOOK_TARGET);
                }
            }
            default -> {
            }
        }
    }
}
