package generated.example.profiles;

@jakarta.persistence.Entity
@jakarta.persistence.Table(name = "profiles", indexes = {
    @jakarta.persistence.Index(name = "uidx_profiles_owner_id", columnList = "owner_id", unique = true)
})
public class Profile {
    public Profile() {}

    @jakarta.persistence.Id
    @jakarta.persistence.GeneratedValue(strategy = jakarta.persistence.GenerationType.IDENTITY)
    @jakarta.persistence.Column(name = "id", nullable = false)
    private java.lang.Integer id;

    public java.lang.Integer getId() {
        return this.id;
    }

    public void setId(java.lang.Integer value) {
        this.id = value;
    }

    @jakarta.persistence.OneToOne(fetch = jakarta.persistence.FetchType.LAZY, optional = false)
    @jakarta.persistence.JoinColumn(name = "owner_id", referencedColumnName = "account_id", nullable = false, unique = true)
    private generated.example.accounts.Account owner;

    public generated.example.accounts.Account getOwner() {
        return this.owner;
    }

    public void setOwner(generated.example.accounts.Account value) {
        this.owner = value;
    }
}