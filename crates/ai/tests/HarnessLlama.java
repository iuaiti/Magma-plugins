import java.util.ArrayList;
import java.util.EnumMap;
import java.util.List;
import java.util.Optional;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.ai.sensing.Sensing;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundEvents;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.animal.equine.Llama;
import net.minecraft.world.entity.decoration.LeashFenceKnotEntity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessLlama extends Llama implements MobShell.Recorded {
    static final LeashFenceKnotEntity KNOT = MobShell.allocate(LeashFenceKnotEntity.class);
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;
    boolean leashed;
    boolean fenced;
    boolean alive;

    HarnessLlama() {
        super(null, null);
    }

    static HarnessLlama create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessLlama mob = MobShell.allocate(HarnessLlama.class);
        MobShell.set(mob, Entity.class, "level", level);
        MobShell.set(mob, Entity.class, "id", id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.LLAMA);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(0.9F, 1.87F));
        MobShell.set(mob, Entity.class, "eyeHeight", 1.7765F);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.set(mob, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        MobShell.set(mob, Mob.class, "sensing", new Sensing(mob));
        SynchedEntityData.Builder data = new SynchedEntityData.Builder(mob);
        mob.defineSynchedData(data);
        MobShell.set(mob, Entity.class, "entityData", data.build());
        mob.random = RandomSource.create(seed);
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.events = new ArrayList<>();
        mob.alive = true;
        mob.navigation = MobShell.navigation(level, mob, mob.events);
        mob.navigation.script = script;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        mob.lookControl = new StandardLookControl(mob);
        mob.moveControl = new MoveControl<>(mob);
        mob.jumpControl = new JumpControl(mob);
        MobShell.set(mob, Mob.class, "navigation", mob.navigation);
        MobShell.set(mob, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(mob, Mob.class, "targetSelector", new GoalSelector());
        level.entities.add(mob);
        return mob;
    }

    @Override
    public List<String> events() {
        return this.events;
    }

    @Override
    protected void defineSynchedData(SynchedEntityData.Builder entityData) {
        HarnessBlaze.define(entityData, "DATA_SHARED_FLAGS_ID", (byte) 0);
        HarnessBlaze.define(entityData, "DATA_AIR_SUPPLY_ID", 300);
        HarnessBlaze.define(entityData, "DATA_CUSTOM_NAME_VISIBLE", false);
        HarnessBlaze.define(entityData, "DATA_CUSTOM_NAME", Optional.empty());
        HarnessBlaze.define(entityData, "DATA_SILENT", false);
        HarnessBlaze.define(entityData, "DATA_NO_GRAVITY", false);
        HarnessBlaze.define(entityData, "DATA_POSE", Pose.STANDING);
        HarnessBlaze.define(entityData, "DATA_TICKS_FROZEN", 0);
        super.defineSynchedData(entityData);
    }

    GoalSelector goals() {
        return this.goalSelector;
    }

    GoalSelector targets() {
        return this.targetSelector;
    }

    boolean jumpingNow() {
        return this.jumping;
    }

    int idle() {
        return this.noActionTime;
    }

    void think() {
        this.serverAiStep();
    }

    void moveTo(double x, double y, double z) {
        MobShell.place(this, x, y, z, 0.9F, 1.87F);
    }

    @Override
    public boolean isLeashed() {
        return this.leashed;
    }

    @Override
    public Entity getLeashHolder() {
        return this.leashed && this.fenced ? KNOT : null;
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        return attribute == Attributes.FOLLOW_RANGE ? 16.0 : 0.2F;
    }

    @Override
    public float maxUpStep() {
        return 0.6F;
    }

    @Override
    public boolean onGround() {
        return true;
    }

    @Override
    public boolean isInLiquid() {
        return false;
    }

    @Override
    public boolean isInWater() {
        return false;
    }

    @Override
    public boolean isInLava() {
        return false;
    }

    @Override
    public boolean isFluidDeepEnoughToSwim(TagKey<Fluid> fluid) {
        return false;
    }

    @Override
    public boolean isAlive() {
        return this.alive;
    }

    @Override
    public PlayerTeam getTeam() {
        return null;
    }

    @Override
    public boolean hasLineOfSight(Entity target) {
        return Math.floorMod(target.getId() * 7 + (int) Math.floor(target.getX()), 3) != 0;
    }

    @Override
    public float getWalkTargetValue(BlockPos pos, LevelReader level) {
        return Math.floorMod(pos.getX() * 7 + pos.getZ() * 13 + pos.getY() * 3, 11);
    }

    @Override
    public LivingEntity getControllingPassenger() {
        return null;
    }

    @Override
    public Entity getFirstPassenger() {
        return null;
    }

    @Override
    public PathNavigation getNavigation() {
        return this.navigation;
    }
}
