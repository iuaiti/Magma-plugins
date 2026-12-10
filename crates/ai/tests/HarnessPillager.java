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
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.item.ItemStack;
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
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.monster.illager.Pillager;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessPillager extends Pillager implements MobShell.Recorded {
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;
    boolean alive;
    int crossbow;
    boolean using;
    int usingTicks;

    HarnessPillager() {
        super(null, null);
    }

    static HarnessPillager create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessPillager mob = MobShell.allocate(HarnessPillager.class);
        MobShell.set(mob, Entity.class, "level", level);
        MobShell.set(mob, Entity.class, "id", id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.PILLAGER);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(0.6F, 1.95F));
        MobShell.set(mob, Entity.class, "eyeHeight", 1.6575F);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.set(mob, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        MobShell.set(mob, Mob.class, "sensing", new Sensing(mob));
        SynchedEntityData.Builder data = new SynchedEntityData.Builder(mob);
        mob.defineSynchedData(data);
        MobShell.set(mob, Entity.class, "entityData", data.build());
        mob.random = RandomSource.create(seed);
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.events = new ArrayList<>();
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
        mob.alive = true;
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
        MobShell.place(this, x, y, z, 0.6F, 1.95F);
    }

    void tickUse() {
        if (this.using) {
            this.usingTicks++;
        }
    }

    @Override
    public boolean isUsingItem() {
        return this.using;
    }

    @Override
    public int getTicksUsingItem() {
        return this.using ? this.usingTicks : 0;
    }

    @Override
    public void startUsingItem(InteractionHand hand) {
        if (this.using) {
            return;
        }
        this.using = true;
        this.usingTicks = 0;
        this.events.add("startUsing " + hand);
    }

    @Override
    public void stopUsingItem() {
        this.using = false;
        this.usingTicks = 0;
        this.events.add("stopUsing");
    }

    @Override
    public void releaseUsingItem() {
        this.events.add("release");
        this.stopUsingItem();
    }

    @Override
    public ItemStack getUseItem() {
        return ItemStack.EMPTY;
    }

    @Override
    public void setChargingCrossbow(boolean charging) {
        this.events.add("charging " + charging);
    }

    @Override
    public void performRangedAttack(LivingEntity target, float power) {
        this.events.add("shoot " + target.getId() + " " + Integer.toString(Float.floatToRawIntBits(power)));
    }

    @Override
    public void setAggressive(boolean aggressive) {
        this.events.add("aggressive " + aggressive);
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
    public ItemStack getItemBySlot(EquipmentSlot slot) {
        boolean held = slot == EquipmentSlot.MAINHAND && this.crossbow == 1 || slot == EquipmentSlot.OFFHAND && this.crossbow == 2;
        return held ? HarnessSkeleton.stack(Items.CROSSBOW) : ItemStack.EMPTY;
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
