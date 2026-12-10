import java.lang.reflect.Constructor;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.LookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.entity.animal.axolotl.Axolotl;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessAxolotl extends Axolotl implements MobShell.Recorded {
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;
    double speedAttribute;
    float step;
    boolean ground;
    boolean water;
    boolean inLove;
    boolean playingDead;
    int age;

    HarnessAxolotl() {
        super(null, null);
    }

    @Override
    public List<String> events() {
        return this.events;
    }

    void install() throws ReflectiveOperationException {
        Class<?> look = Class.forName("net.minecraft.world.entity.animal.axolotl.Axolotl$AxolotlLookControl");
        Constructor<?> looking = look.getDeclaredConstructor(Axolotl.class, Axolotl.class, int.class);
        looking.setAccessible(true);
        this.lookControl = (LookControl) looking.newInstance(this, this, 20);
        Class<?> move = Class.forName("net.minecraft.world.entity.animal.axolotl.Axolotl$AxolotlMoveControl");
        Constructor<?> moving = move.getDeclaredConstructor(Axolotl.class);
        moving.setAccessible(true);
        this.moveControl = (MoveControl) moving.newInstance(this);
        this.jumpControl = new JumpControl(this);
        MobShell.set(this, Mob.class, "navigation", this.navigation);
        MobShell.set(this, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(this, Mob.class, "targetSelector", new GoalSelector());
    }

    boolean jumpingNow() {
        return this.jumping;
    }

    void think() {
        this.serverAiStep();
    }

    void moveTo(double x, double y, double z) {
        MobShell.place(this, x, y, z, 0.9F, 0.9F);
    }

    @Override
    public boolean isPlayingDead() {
        return this.playingDead;
    }

    @Override
    public void setPlayingDead(boolean playingDead) {
        if (playingDead != this.playingDead) {
            this.events.add("playingDead " + playingDead);
        }
        this.playingDead = playingDead;
    }

    @Override
    public boolean addEffect(MobEffectInstance effect, Entity source) {
        this.events.add("effect " + effect.getEffect().getRegisteredName() + " " + effect.getDuration() + " " + effect.getAmplifier());
        return true;
    }

    @Override
    public boolean isNoAi() {
        return false;
    }

    @Override
    public boolean isWithinMeleeAttackRange(LivingEntity target) {
        double dx = target.getX() - this.getX();
        double dz = target.getZ() - this.getZ();
        return dx * dx + dz * dz < 4.0;
    }

    @Override
    public boolean doHurtTarget(ServerLevel level, Entity target) {
        this.events.add("hurt " + target.getId());
        return true;
    }

    @Override
    public void swingForAttack(net.minecraft.world.InteractionHand hand) {
        this.events.add("swing");
    }

    @Override
    public boolean isShiftKeyDown() {
        return false;
    }

    @Override
    public ItemStack getItemBySlot(EquipmentSlot slot) {
        return ItemStack.EMPTY;
    }

    @Override
    public PlayerTeam getTeam() {
        return null;
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    protected double getDefaultGravity() {
        return 0.08;
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        if (attribute == Attributes.FOLLOW_RANGE) {
            return 35.0;
        }
        return attribute == Attributes.TEMPT_RANGE ? 10.0 : this.speedAttribute;
    }

    @Override
    public boolean isEyeInFluid(TagKey<Fluid> fluid) {
        return false;
    }

    @Override
    public boolean isNoGravity() {
        return false;
    }

    @Override
    public float maxUpStep() {
        return this.step;
    }

    @Override
    public boolean onGround() {
        return this.ground;
    }

    @Override
    public boolean isInWater() {
        return this.water;
    }

    @Override
    public boolean isInLiquid() {
        return this.isInWater() || this.isInLava();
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
    public boolean isOnFire() {
        return false;
    }

    @Override
    public boolean isAlive() {
        return true;
    }

    @Override
    public boolean isInLove() {
        return this.inLove;
    }

    @Override
    public int getAge() {
        return this.age;
    }

    @Override
    public double getVisibilityPercent(ServerLevel level, Entity targeting) {
        return 1.0;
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
    public void spawnChildFromBreeding(ServerLevel level, Animal partner) {
        this.events.add("breed " + partner.getId());
    }

    @Override
    public LivingEntity getControllingPassenger() {
        return null;
    }

    @Override
    public boolean isInvisible() {
        return false;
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
