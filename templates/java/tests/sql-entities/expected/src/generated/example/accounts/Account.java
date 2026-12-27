package generated.example.accounts;

@jakarta.persistence.Entity
@jakarta.persistence.Table(name = "accounts", indexes = {
    @jakarta.persistence.Index(name = "account_label_idx", columnList = "label", unique = false)
})
public class Account {
    public Account() {}

    @jakarta.persistence.Id
    @jakarta.persistence.GeneratedValue(strategy = jakarta.persistence.GenerationType.UUID)
    @jakarta.persistence.Column(name = "account_id", nullable = false)
    private java.util.UUID id;

    public java.util.UUID getId() {
        return this.id;
    }

    public void setId(java.util.UUID value) {
        this.id = value;
    }

    @jakarta.persistence.Column(name = "label", nullable = false, length = 80)
    private java.lang.String label;

    public java.lang.String getLabel() {
        return this.label;
    }

    public void setLabel(java.lang.String value) {
        this.label = value;
    }

    @jakarta.persistence.ManyToOne(fetch = jakarta.persistence.FetchType.LAZY, optional = true)
    @jakarta.persistence.JoinColumn(name = "sponsor", referencedColumnName = "account_id", nullable = true)
    private generated.example.accounts.Account sponsor;

    public generated.example.accounts.Account getSponsor() {
        return this.sponsor;
    }

    public void setSponsor(generated.example.accounts.Account value) {
        this.sponsor = value;
    }

    public enum StatusValue {
        NEW("new-account"),
        ACTIVE("ACTIVE");

        @jakarta.persistence.EnumeratedValue
        public final java.lang.String value;

        StatusValue(java.lang.String value) {
            this.value = value;
        }
    }

    @jakarta.persistence.Enumerated(jakarta.persistence.EnumType.STRING)
    @jakarta.persistence.Column(name = "status", nullable = true, columnDefinition = "example_accounts_status")
    private StatusValue status;

    public StatusValue getStatus() {
        return this.status;
    }

    public void setStatus(StatusValue value) {
        this.status = value;
    }

    public enum TierValue {
        NORMAL(10),
        PREMIUM(40000);

        public final int value;

        TierValue(int value) {
            this.value = value;
        }

        @jakarta.persistence.Converter
        public static class AccountConverter implements jakarta.persistence.AttributeConverter<TierValue, java.lang.Integer> {
            @java.lang.Override
            public java.lang.Integer convertToDatabaseColumn(TierValue attribute) {
                return attribute == null ? null : attribute.value;
            }

            @java.lang.Override
            public TierValue convertToEntityAttribute(java.lang.Integer value) {
                if (value == null) return null;
                for (TierValue candidate : values()) {
                    if (candidate.value == value) return candidate;
                }
                throw new java.lang.IllegalArgumentException("Unknown TierValue: " + value);
            }
        }
    }

    @jakarta.persistence.Convert(converter = TierValue.AccountConverter.class)
    @jakarta.persistence.Column(name = "tier", nullable = true)
    private TierValue tier;

    public TierValue getTier() {
        return this.tier;
    }

    public void setTier(TierValue value) {
        this.tier = value;
    }

    @jakarta.persistence.Column(name = "metadata", nullable = true, columnDefinition = "jsonb")
    private java.lang.String metadata;

    public java.lang.String getMetadata() {
        return this.metadata;
    }

    public void setMetadata(java.lang.String value) {
        this.metadata = value;
    }

    @jakarta.persistence.Column(name = "jakarta", nullable = true)
    private java.lang.String jakarta_;

    public java.lang.String getJakarta_() {
        return this.jakarta_;
    }

    public void setJakarta_(java.lang.String value) {
        this.jakarta_ = value;
    }

    @jakarta.persistence.Column(name = "preferences", nullable = true, columnDefinition = "jsonb")
    private java.lang.String preferences;

    public java.lang.String getPreferences() {
        return this.preferences;
    }

    public void setPreferences(java.lang.String value) {
        this.preferences = value;
    }

    @jakarta.persistence.Column(name = "created", nullable = false, updatable = false)
    private java.time.Instant created;

    public java.time.Instant getCreated() {
        return this.created;
    }

    @jakarta.persistence.Column(name = "updated", nullable = false)
    private java.math.BigDecimal updated;

    public java.math.BigDecimal getUpdated() {
        return this.updated;
    }

    public void setUpdated(java.math.BigDecimal value) {
        this.updated = value;
    }

    @jakarta.persistence.PrePersist
    protected void beforeInsert() {
        this.created = java.time.Instant.now();
        this.updated = java.math.BigDecimal.valueOf(java.lang.System.currentTimeMillis(), 3);
    }

    @jakarta.persistence.PreUpdate
    protected void beforeUpdate() {
        this.updated = java.math.BigDecimal.valueOf(java.lang.System.currentTimeMillis(), 3);
    }
}