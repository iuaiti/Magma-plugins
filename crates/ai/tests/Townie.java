import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Set;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.ai.Brain;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.memory.MemoryModuleType;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.npc.villager.Villager;
import net.minecraft.world.entity.npc.villager.VillagerData;
import net.minecraft.world.entity.npc.villager.VillagerProfession;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.BedBlock;
import net.minecraft.world.level.pathfinder.Node;
import net.minecraft.world.level.pathfinder.Path;
import net.minecraft.world.phys.Vec3;

final class Townie extends Villager implements MobShell.Recorded {
    static List<ResourceKey<VillagerProfession>> professions;
    boolean baby;
    boolean sleeping;
    boolean alive;
    boolean restocks;
    boolean passenger;
    boolean inWater;
    int profession;
    int xp;
    int tier;
    List<String> log;
    Scripted scripted;
    net.minecraft.world.item.trading.MerchantOffers offers;
    Townie offspring;
    RandomSource breedScript;

    Townie() {
        super(null, null);
    }

    @Override
    public boolean isInWater() {
        return this.inWater;
    }

    @Override
    public boolean isInLiquid() {
        return this.isInWater() || this.isInLava();
    }

    static final class Scripted extends MobShell.Navigation {
        List<String> log;
        RandomSource pathScript;

        @Override
        public Path createPath(final Set<BlockPos> targets, final int reachRange) {
            List<BlockPos> listed = new ArrayList<>(targets);
            StringBuilder line = new StringBuilder("paths " + reachRange);
            for (BlockPos target : listed) {
                line.append(' ').append(target.getX()).append(',').append(target.getY()).append(',').append(target.getZ());
            }
            listed.sort(Comparator.<BlockPos>comparingInt(BlockPos::getX).thenComparingInt(BlockPos::getY).thenComparingInt(BlockPos::getZ));
            int outcome = this.pathScript.nextInt(4);
            line.append(" -> ").append(outcome);
            this.log.add(line.toString());
            if (outcome == 0) {
                return null;
            }
            BlockPos target = listed.get(this.pathScript.nextInt(listed.size()));
            return new Path(List.of(new Node(target.getX(), target.getY(), target.getZ())), target, outcome != 1);
        }

        @Override
        public Path createPath(BlockPos target, int accuracy) {
            int outcome = this.pathScript.nextInt(3);
            this.log.add("path " + target.getX() + "," + target.getY() + "," + target.getZ() + " " + accuracy + " -> " + outcome);
            if (outcome == 0) {
                return null;
            }
            return new Path(List.of(new Node(target.getX(), target.getY(), target.getZ())), target, outcome == 2);
        }
    }

    static void bootstrap() {
        professions = List.of(VillagerProfession.NONE, VillagerProfession.FARMER, VillagerProfession.NITWIT, VillagerProfession.ARMORER);
    }

    static Holder<VillagerProfession> profession(int index) {
        return BuiltInRegistries.VILLAGER_PROFESSION.getOrThrow(professions.get(index));
    }

    static Townie create(MobShell.Shell level, int id, long seed, List<String> log, List<MemoryModuleType<?>> memories) {
        Townie body = MobShell.allocate(Townie.class);
        MobShell.set(body, Entity.class, "level", level);
        MobShell.set(body, Entity.class, "id", id);
        MobShell.set(body, Entity.class, "type", EntityTypes.VILLAGER);
        MobShell.set(body, Entity.class, "random", RandomSource.create(seed));
        MobShell.set(body, Entity.class, "dimensions", EntityDimensions.scalable(0.6F, 1.95F));
        MobShell.set(body, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.place(body, 0.5, 0.0, 0.5, 0.6F, 1.95F);
        body.alive = true;
        body.tier = 1;
        body.log = log;
        body.scripted = MobShell.allocate(Scripted.class);
        body.scripted.log = log;
        body.scripted.pathScript = RandomSource.create(seed + 1);
        Brain<Townie> brain = Brain.<Townie>provider(memories, List.of(), b -> List.of()).makeBrain(body, Brain.Packed.EMPTY);
        MobShell.set(body, LivingEntity.class, "brain", brain);
        level.entities.add(body);
        return body;
    }

    @Override
    public int hashCode() {
        return this.getId();
    }

    @Override
    public boolean equals(Object other) {
        return this == other;
    }

    @Override
    public net.minecraft.world.item.trading.MerchantOffers getOffers() {
        return this.offers;
    }

    @Override
    public void setDropChance(EquipmentSlot slot, float chance) {
        this.log.add("drop " + slot.getName() + " " + Float.floatToIntBits(chance));
    }

    @Override
    public boolean dropFromGiftLootTable(ServerLevel level, ResourceKey<net.minecraft.world.level.storage.loot.LootTable> key, java.util.function.BiConsumer<ServerLevel, ItemStack> consumer) {
        this.log.add("gift " + key.identifier().getPath());
        return true;
    }

    @Override
    public void gossip(ServerLevel level, Villager target, long timestamp) {
        this.log.add("gossip " + target.getId() + " " + timestamp);
    }

    @Override
    public void setAge(int age) {
        this.log.add("age " + this.getId() + " " + age);
    }

    @Override
    public Villager getBreedOffspring(ServerLevel level, net.minecraft.world.entity.AgeableMob partner) {
        boolean born = this.breedScript.nextInt(3) != 0;
        this.log.add("offspring " + partner.getId() + " " + born);
        return born ? this.offspring : null;
    }

    @Override
    public List<String> events() {
        return this.log;
    }

    @Override
    public int getAge() {
        return this.baby ? -1 : 0;
    }

    @Override
    public boolean isSleeping() {
        return this.sleeping;
    }

    @Override
    public boolean isAlive() {
        return this.alive;
    }

    @Override
    public VillagerData getVillagerData() {
        return Villager.createDefaultVillagerData().withProfession(profession(this.profession)).withLevel(this.tier);
    }

    @Override
    public void setVillagerData(VillagerData data) {
        this.profession = professions.indexOf(data.profession().unwrapKey().orElseThrow());
        this.log.add("profession " + this.profession);
    }

    @Override
    public void refreshBrain(ServerLevel level) {
        this.log.add("refresh");
    }

    @Override
    public boolean isPassenger() {
        return this.passenger;
    }

    @Override
    public boolean startSleeping(BlockPos pos) {
        boolean bed = this.level().getBlockState(pos).getBlock() instanceof BedBlock;
        this.log.add("sleep " + pos.getX() + "," + pos.getY() + "," + pos.getZ() + " " + bed);
        if (bed) {
            this.sleeping = true;
            MobShell.place(this, pos.getX() + 0.5, pos.getY() + 0.6875, pos.getZ() + 0.5, 0.6F, 1.95F);
        }
        return bed;
    }

    @Override
    public void stopSleeping() {
        this.sleeping = false;
        this.log.add("wake");
        this.getBrain().setMemory(MemoryModuleType.LAST_WOKEN, this.level().getGameTime());
    }

    @Override
    public JumpControl getJumpControl() {
        List<String> events = this.log;
        return new JumpControl(this) {
            @Override
            public void jump() {
                events.add("jump");
            }
        };
    }

    @Override
    public int getVillagerXp() {
        return this.xp;
    }

    @Override
    public PathNavigation getNavigation() {
        return this.scripted;
    }

    @Override
    public void playWorkSound() {
        this.log.add("work sound");
    }

    @Override
    public boolean shouldRestock(ServerLevel level) {
        return this.restocks;
    }

    @Override
    public void restock() {
        this.log.add("restock");
    }

    @Override
    public void setItemSlot(EquipmentSlot slot, ItemStack itemStack) {
        this.log.add("hold " + slot.getName() + " " + BuiltInRegistries.ITEM.getKey(itemStack.getItem()).getPath());
    }
}
