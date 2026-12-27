package generated.example.accounts;

import generated.example.profiles.Membership;
import generated.example.profiles.Profile;
import jakarta.persistence.Column;
import jakarta.persistence.JoinColumn;
import jakarta.persistence.ManyToOne;
import jakarta.persistence.OneToOne;
import java.math.BigDecimal;
import java.util.UUID;

public class Check {
    public static void main(String[] args) throws ReflectiveOperationException {
        Account account = new Account();
        account.beforeInsert();
        var created = account.getCreated();
        assert created != null && account.getUpdated().scale() == 3;
        assert !Account.class.getDeclaredField("created").getAnnotation(Column.class).updatable();
        account.setJakarta_("test");
        assert account.getJakarta_().equals("test");
        account.setUpdated(BigDecimal.ZERO);
        account.beforeUpdate();
        assert account.getUpdated().signum() > 0 && account.getCreated().equals(created);
        assert Account.StatusValue.NEW.value.equals("new-account");
        assert Account.TierValue.PREMIUM.value == 50;

        var sponsor = Account.class.getDeclaredField("sponsor");
        assert sponsor.getAnnotation(ManyToOne.class).optional();
        var owner = Profile.class.getDeclaredField("owner");
        assert !owner.getAnnotation(OneToOne.class).optional();
        assert owner.getAnnotation(JoinColumn.class).referencedColumnName().equals("account_id");
        var id = UUID.randomUUID();
        var org = UUID.randomUUID();
        assert new Membership.MembershipId(id, org).equals(new Membership.MembershipId(id, org));
    }
}
