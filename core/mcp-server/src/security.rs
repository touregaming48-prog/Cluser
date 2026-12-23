//! Garde-fous de sécurité défensifs et coupe-circuit anti-boucle pour `core/mcp-server` (Run 2 — A7).
//!
//! Protège l'utilisateur avant toute exécution OS :
//! - Refus automatique des saisies dans les champs mot de passe, OTP, clé API ou carte bancaire.
//! - Détection des clics critiques (paiement, commande, suppression définitive) exigeant une
//!   confirmation explicite fraîche (jamais couverte par une autorisation de session ni `--no-ipc`).
//! - Coupe-circuit anti-boucle après `MAX_CONSECUTIVE_IDENTICAL_CALLS` appels identiques d'affilée,
//!   sans jamais conserver de texte saisi en clair dans la signature.

use noname_protocol::UiRole;
use serde_json::{Map, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

pub const MAX_CONSECUTIVE_IDENTICAL_CALLS: usize = 3;

/// Normalise une chaîne pour la détection défensive (minuscules, sans accents français courants).
fn normalize_for_match(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars().flat_map(char::to_lowercase) {
        let mapped = match ch {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' | 'ä' => 'a',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'î' | 'ï' => 'i',
            'ç' => 'c',
            '’' | '‘' => '\'',
            other => other,
        };
        out.push(mapped);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Détecte si un champ cible est sensible (mot de passe, secret, carte bancaire…).
/// Retourne `Some(catégorie)` pour bloquer la saisie automatique.
pub fn check_sensitive_input_field(name: &str) -> Option<&'static str> {
    let norm = normalize_for_match(name);
    if norm.is_empty() {
        return None;
    }

    const PASSWORD_PATTERNS: &[&str] = &[
        "password",
        "passwd",
        "mot de passe",
        "passcode",
        "code pin",
        "pin code",
        "api key",
        "cle api",
        "secret",
        "otp",
        "2fa",
        "totp",
        "code de verification",
        "verification code",
    ];
    if PASSWORD_PATTERNS.iter().any(|p| norm.contains(p)) {
        return Some("champ mot de passe / secret");
    }

    const PAYMENT_PATTERNS: &[&str] = &[
        "card number",
        "numero de carte",
        "credit card",
        "debit card",
        "carte bancaire",
        "cvv",
        "cvc",
        "csc",
        "cryptogramme",
        "security code",
        "iban",
        "bic",
        "rib",
        "date d'expiration",
        "expiration",
        "titulaire de la carte",
    ];
    if PAYMENT_PATTERNS.iter().any(|p| norm.contains(p)) {
        return Some("champ bancaire / paiement");
    }

    None
}

/// Détecte si un clic cible une action critique (paiement, commande, suppression définitive).
/// Ne déclenche que sur les rôles cliquables (pas sur un champ texte).
pub fn check_critical_click(role: &UiRole, name: &str) -> Option<&'static str> {
    if !matches!(
        role,
        UiRole::Btn | UiRole::Link | UiRole::Menu | UiRole::Item | UiRole::Other
    ) {
        return None;
    }

    let norm = normalize_for_match(name);
    if norm.is_empty() {
        return None;
    }

    const FINANCIAL_PATTERNS: &[&str] = &[
        "payer",
        "pay now",
        "commander",
        "place order",
        "complete order",
        "confirm order",
        "valider la commande",
        "acheter maintenant",
        "buy now",
        "confirmer le paiement",
        "confirm payment",
        "effectuer le virement",
        "wire transfer",
        "send money",
        "envoyer de l'argent",
        "proceed to pay",
    ];
    if FINANCIAL_PATTERNS.iter().any(|p| norm.contains(p)) {
        return Some("paiement / commande");
    }

    const DESTRUCTIVE_PATTERNS: &[&str] = &[
        "supprimer definitivement",
        "delete permanently",
        "delete account",
        "supprimer le compte",
        "empty trash",
        "vider la corbeille",
        "formater",
        "format disk",
        "factory reset",
        "reinitialiser",
        "desinstaller",
        "uninstall",
        "destroy",
        "revoke",
    ];
    if DESTRUCTIVE_PATTERNS.iter().any(|p| norm.contains(p)) {
        return Some("action destructive / suppression");
    }

    None
}

fn redact_value(val: &Value) -> Value {
    match val {
        Value::Object(map) => {
            let mut out = Map::with_capacity(map.len());
            for (k, v) in map {
                if k == "text" {
                    if let Some(s) = v.as_str() {
                        let mut hasher = DefaultHasher::new();
                        s.hash(&mut hasher);
                        let hash = hasher.finish();
                        let redacted =
                            format!("<redacted:len={},hash={hash:016x}>", s.chars().count());
                        out.insert(k.clone(), Value::String(redacted));
                        continue;
                    }
                }
                out.insert(k.clone(), redact_value(v));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(redact_value).collect()),
        other => other.clone(),
    }
}

/// Coupe-circuit anti-boucle : bloque un outil appelé plus de `MAX_CONSECUTIVE_IDENTICAL_CALLS`
/// fois d'affilée avec les mêmes arguments (sans jamais retenir de texte saisi en clair).
#[derive(Default)]
pub struct LoopBreaker {
    last_signature: Option<String>,
    consecutive_count: usize,
}

impl LoopBreaker {
    pub fn record_and_check(&mut self, tool: &str, args: &Value) -> Result<(), String> {
        let sanitized = redact_value(args);
        let signature = format!("{tool}:{sanitized}");
        if self.last_signature.as_deref() == Some(signature.as_str()) {
            self.consecutive_count += 1;
        } else {
            self.last_signature = Some(signature);
            self.consecutive_count = 1;
        }

        if self.consecutive_count > MAX_CONSECUTIVE_IDENTICAL_CALLS {
            return Err(format!(
                "Coupe-circuit anti-boucle : l'outil '{tool}' a été appelé {} fois de suite avec les mêmes paramètres. Change de stratégie (ex. get_ui_tree avec filter, scroll_element, ou demande à l'utilisateur).",
                self.consecutive_count
            ));
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn last_signature(&self) -> Option<&str> {
        self.last_signature.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn detects_password_and_payment_fields_fr_and_en() {
        assert_eq!(
            check_sensitive_input_field("Mot de passe"),
            Some("champ mot de passe / secret")
        );
        assert_eq!(
            check_sensitive_input_field("Enter Password"),
            Some("champ mot de passe / secret")
        );
        assert_eq!(
            check_sensitive_input_field("Clé API"),
            Some("champ mot de passe / secret")
        );
        assert_eq!(
            check_sensitive_input_field("Code de vérification (2FA)"),
            Some("champ mot de passe / secret")
        );
        assert_eq!(
            check_sensitive_input_field("Numéro de carte bancaire"),
            Some("champ bancaire / paiement")
        );
        assert_eq!(
            check_sensitive_input_field("CVV / CVC"),
            Some("champ bancaire / paiement")
        );
        assert_eq!(
            check_sensitive_input_field("IBAN"),
            Some("champ bancaire / paiement")
        );
        assert_eq!(
            check_sensitive_input_field("Date d’expiration"),
            Some("champ bancaire / paiement")
        );
    }

    #[test]
    fn allows_normal_input_fields() {
        assert_eq!(check_sensitive_input_field("Éditeur de texte"), None);
        assert_eq!(check_sensitive_input_field("Rechercher sur YouTube"), None);
        assert_eq!(check_sensitive_input_field("Prénom"), None);
        assert_eq!(check_sensitive_input_field("Adresse e-mail"), None);
    }

    #[test]
    fn detects_critical_payment_and_delete_buttons_fr_and_en() {
        assert_eq!(
            check_critical_click(&UiRole::Btn, "Payer maintenant"),
            Some("paiement / commande")
        );
        assert_eq!(
            check_critical_click(&UiRole::Btn, "Valider la commande"),
            Some("paiement / commande")
        );
        assert_eq!(
            check_critical_click(&UiRole::Btn, "Place order"),
            Some("paiement / commande")
        );
        assert_eq!(
            check_critical_click(&UiRole::Link, "Buy now"),
            Some("paiement / commande")
        );
        assert_eq!(
            check_critical_click(&UiRole::Btn, "Supprimer définitivement"),
            Some("action destructive / suppression")
        );
        assert_eq!(
            check_critical_click(&UiRole::Btn, "Delete account"),
            Some("action destructive / suppression")
        );
        assert_eq!(
            check_critical_click(&UiRole::Menu, "Vider la corbeille"),
            Some("action destructive / suppression")
        );
    }

    #[test]
    fn ignores_safe_buttons_and_edit_fields() {
        assert_eq!(check_critical_click(&UiRole::Btn, "Enregistrer"), None);
        assert_eq!(check_critical_click(&UiRole::Btn, "Continuer"), None);
        assert_eq!(
            check_critical_click(&UiRole::Edit, "Payer maintenant"),
            None
        );
        assert_eq!(
            check_critical_click(&UiRole::Text, "Supprimer le compte"),
            None
        );
    }

    #[test]
    fn loop_breaker_blocks_fourth_identical_call_and_resets_on_change() {
        let mut lb = LoopBreaker::default();
        let args = json!({ "id": 5 });
        assert!(lb.record_and_check("click_element", &args).is_ok());
        assert!(lb.record_and_check("click_element", &args).is_ok());
        assert!(lb.record_and_check("click_element", &args).is_ok());
        assert!(lb
            .record_and_check("click_element", &args)
            .expect_err("4th identical call must be blocked")
            .contains("Coupe-circuit anti-boucle"));

        // Different call resets the streak
        assert!(lb
            .record_and_check("scroll_element", &json!({ "direction": "down" }))
            .is_ok());
        assert!(lb.record_and_check("click_element", &args).is_ok());
    }

    #[test]
    fn loop_breaker_never_retains_plaintext_typed_secrets() {
        let mut lb = LoopBreaker::default();
        lb.record_and_check(
            "type_text",
            &json!({ "id": 1, "text": "MyTopSecretValue_42!" }),
        )
        .unwrap();
        let sig = lb.last_signature().expect("signature stored");
        assert!(!sig.contains("MyTopSecretValue_42!"));
        assert!(sig.contains("<redacted:len=20,hash="));
    }
}
