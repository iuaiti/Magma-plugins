import net.minecraft.core.Holder;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.damagesource.DamageSource;
import net.minecraft.world.damagesource.DamageType;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.player.Abilities;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.scores.PlayerTeam;

final class Master extends ServerPlayer {
    static final DamageSource HURT = new DamageSource(Holder.direct(new DamageType("generic", 0.1F)));
    boolean spectator;
    boolean retaliates;
    boolean wet;
    LivingEntity hurtBy;
    int hurtByTime;
    LivingEntity hurt;
    int hurtTime;

    Master() {
        super(null, null, null, null);
    }

    static Master create(MobShell.Shell level, int id) {
        Master master = MobShell.allocate(Master.class);
        MobShell.set(master, Entity.class, "level", level);
        MobShell.set(master, Entity.class, "id", id);
        MobShell.set(master, Entity.class, "eyeHeight", 1.62F);
        MobShell.set(master, Entity.class, "uuid", new java.util.UUID(0L, id));
        MobShell.set(master, Player.class, "abilities", new Abilities());
        MobShell.set(master, Entity.class, "type", EntityTypes.PLAYER);
        level.players.add(master);
        return master;
    }

    void moveTo(double x, double y, double z) {
        MobShell.place(this, x, y, z, 0.6F, 1.8F);
    }

    @Override
    public boolean isInWater() {
        return this.wet;
    }

    @Override
    public boolean isInLiquid() {
        return this.isInWater() || this.isInLava();
    }

    @Override
    public boolean isSpectator() {
        return this.spectator;
    }

    @Override
    public boolean isCreative() {
        return false;
    }

    @Override
    public PlayerTeam getTeam() {
        return null;
    }

    @Override
    public boolean isAlive() {
        return true;
    }

    @Override
    public double getVisibilityPercent(ServerLevel level, Entity targeting) {
        return 1.0;
    }

    @Override
    public DamageSource getLastDamageSource(int timeout) {
        return this.retaliates ? HURT : null;
    }

    @Override
    public LivingEntity getLastHurtByMob() {
        return this.hurtBy;
    }

    @Override
    public int getLastHurtByMobTimestamp() {
        return this.hurtByTime;
    }

    @Override
    public LivingEntity getLastHurtMob() {
        return this.hurt;
    }

    @Override
    public int getLastHurtMobTimestamp() {
        return this.hurtTime;
    }

    @Override
    public boolean canHarmPlayer(Player other) {
        return true;
    }

    @Override
    public ItemStack getItemBySlot(EquipmentSlot slot) {
        return ItemStack.EMPTY;
    }
}
