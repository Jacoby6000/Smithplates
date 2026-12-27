package generated.example.profiles;

@jakarta.persistence.Entity
@jakarta.persistence.Table(name = "memberships")
@jakarta.persistence.IdClass(Membership.MembershipId.class)
public class Membership {
    public Membership() {}

    public record MembershipId(java.util.UUID account, java.util.UUID organization) implements java.io.Serializable {}

    @jakarta.persistence.Id
    @jakarta.persistence.Column(name = "account", nullable = false)
    private java.util.UUID account;

    public java.util.UUID getAccount() {
        return this.account;
    }

    public void setAccount(java.util.UUID value) {
        this.account = value;
    }

    @jakarta.persistence.ManyToOne(fetch = jakarta.persistence.FetchType.LAZY, optional = false)
    @jakarta.persistence.JoinColumn(name = "account", referencedColumnName = "account_id", nullable = false, insertable = false, updatable = false)
    private generated.example.accounts.Account accountReference;

    public generated.example.accounts.Account getAccountReference() {
        return this.accountReference;
    }

    @jakarta.persistence.Id
    @jakarta.persistence.Column(name = "organization", nullable = false)
    private java.util.UUID organization;

    public java.util.UUID getOrganization() {
        return this.organization;
    }

    public void setOrganization(java.util.UUID value) {
        this.organization = value;
    }
}