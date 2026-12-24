//! Assistant de programmation d'un module, calqué sur les fenêtres 00, 01,
//! 03, 04 et 05 de Palinc_Test (doc. 3380.525.03, textes de palinc_dico.txt),
//! et protocole Palinc.log. Portage de la vue « Programmation des modules »
//! de fia_gui.py : mêmes enchaînements, mêmes messages, mêmes limites.
//!
//! L'interface affiche l'état (`Assistant`) et envoie chaque action avec les
//! champs saisis (`Champs`) ; les séquences série (lire, vérifier le type,
//! vérifier que la nouvelle adresse est libre, renuméroter, faire tourner,
//! calibrer) s'exécutent ici, d'un bloc, dans le fil série.

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use crate::bus_modules::{decrire_type, format_serie, format_version, serie_decimale, BusModules};
use crate::horloge::DateHeure;
use crate::message::{Message, Param};
use crate::msg;
use crate::tables::tables;
use crate::{Consigner, Niveau};

/// Pause après un changement d'adresse ou une calibration.
const PAUSE_MODULE: Duration = Duration::from_millis(200);

/// Champs de la fenêtre, envoyés avec chaque action.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Champs {
    /// Fenêtre 01, étape 2 (et colonne de droite) : adresse actuelle du module.
    pub adresse: String,
    /// Étape 6 : adresse à donner au module.
    pub nouvelle_adresse: String,
    /// Étape 4 : « 40 », « 62 », « 80 » ou « 2 ».
    pub nb_positions: String,
    /// Étape 3 : palette de plus de 180 mm.
    pub grand: bool,
    pub serie: String,
    pub i_repos: String,
    pub i_rot: String,
    /// Fenêtre 04, étape 2 : position notée d'après la liste de sérigraphie.
    pub position_calib: String,
    /// Colonne de droite : essai « aller à une position ».
    pub position_essai: String,
    /// Fenêtre 05.
    pub protocole: ValeursProtocole,
    pub remarque: String,
    /// Écriture déjà confirmée par l'utilisateur (adresse, réparation).
    pub confirme: bool,
    /// Module du tableau de Sierre choisi à droite (clé : « destination »).
    pub place: String,
    /// Cavalier « Jumper Test » posé sur la carte : le module répond à 000.
    pub cavalier: bool,
    /// Table calculée : numéro de la palette visible.
    pub palette_visible: String,
    /// Lecture à l'unité : commande en hexadécimal, élément (calibration).
    pub commande: String,
    pub element: String,
}

/// Colonnes de Palinc.log (fenêtre 05).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ValeursProtocole {
    pub serie: String,
    #[serde(rename = "type")]
    pub type_module: String,
    pub adresse: String,
    pub pulses: String,
    pub i_repos: String,
    pub i_rot: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Fenêtre 00 (le port est déjà ouvert sur le bus des modules).
    Demarrer,
    Precedent,
    Suivant,
    Redemarrer,
    /// Fenêtre 03 : un tour presque complet.
    Tourner,
    /// Fenêtre 04, étapes 1 et 4.
    Pulse1,
    Pulse2,
    /// [Step] / [STEP] : une palette.
    Pas,
    Zero,
    /// Essai : aller à `position_essai`.
    Aller,
    /// [?] : type, numéro de série, position, version.
    Lire,
    Protocoler,
    NePasProtocoler,
    /// Remet le type et l'adresse prévus à Sierre (par le contrôleur).
    Reparer,
    // Par le contrôleur seulement (service/programmation.rs) :
    /// Réglages et table de calibration dans un fichier.
    Sauvegarder,
    /// Réécrit la table de calibration de la dernière sauvegarde.
    Restaurer,
    /// Écrit une table de calibration calculée comme Palinc_Test.
    TableCalculee,
    /// Passe par toutes les positions et relit chacune.
    Tester,
    /// Une lecture à l'unité, réponse brute.
    LireBrut,
}

/// État affiché de l'assistant (au départ : fenêtre 00).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Assistant {
    /// Fenêtre affichée : 0, 1, 2 (cavalier de test à retirer), 3, 4 ou 5.
    pub page: u8,
    /// Fenêtre 03 : calibration lancée (CALB) ; étapes 3 et 4 visibles.
    pub calib_demarree: bool,
    /// Fenêtre 04 : palette enregistrée (WIN) ; étapes 4 à 7 visibles.
    pub calib_validee: bool,
    pub pulses1: u32,
    pub pulses2: u32,
    /// Message d'erreur de la fenêtre (comme les boîtes de Palinc).
    pub message: Option<Message>,
}

/// Ligne de la liste des modules trouvés.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LigneModule {
    pub adresse: u8,
    pub type_texte: Param,
    pub position: String,
}

impl LigneModule {
    pub fn new(adresse: u8, type_module: Option<u8>, position: Option<u8>) -> Self {
        LigneModule {
            adresse,
            type_texte: decrire_type(type_module),
            position: position.map_or("?".into(), |p| p.to_string()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Confirmation {
    pub titre: Message,
    pub message: Message,
}

/// Champs de l'interface à mettre à jour après une action.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Maj {
    pub adresse: Option<String>,
    pub nouvelle_adresse: Option<String>,
    pub nb_positions: Option<String>,
    pub grand: Option<bool>,
    pub serie: Option<String>,
    pub position_essai: Option<String>,
    pub info_module: Option<Message>,
    pub protocole: Option<ValeursProtocole>,
    pub remarque: Option<String>,
    /// Case « Jumper Test » (décochée quand la fenêtre 02 est passée).
    pub cavalier: Option<bool>,
    /// Ligne à ajouter ou mettre à jour dans la liste des modules.
    pub module: Option<LigneModule>,
    /// Ligne à retirer (module renuméroté).
    pub module_retire: Option<u8>,
    /// À demander à l'utilisateur, puis renvoyer l'action avec `confirme`.
    pub confirmer: Option<Confirmation>,
}

/// Ce dont l'assistant a besoin hors du bus.
pub struct Contexte<'a> {
    pub consigner: Consigner<'a>,
    pub chemin_protocole: &'a Path,
    pub quand: DateHeure,
}

// ------------------------------------------------------------- tables Palinc
/// Type renvoyé par le module (DD) pour un nombre de positions (« 62 » -> 2).
pub fn type_par_positions(nb: &str) -> Option<u8> {
    tables().palinc.type_par_positions.get(nb).copied()
}

/// Nombre de positions pour un type lu (2 -> « 62 »).
pub fn positions_par_type(t: u8) -> Option<String> {
    tables().palinc.type_par_positions.iter().find(|(_, &v)| v == t).map(|(k, _)| k.clone())
}

/// « Limites: 8 à 12 »...
pub fn limites_pulses(nb: &str) -> Option<(u32, u32)> {
    tables().palinc.limites_pulses.get(nb).map(|l| (l[0], l[1]))
}

/// Limite du courant en mouvement selon « > 180 mm » (« < 110 » ou « < 170 »).
pub fn courant_rotation(grand: bool) -> &'static str {
    let c = &tables().palinc.courant_rotation;
    if grand {
        &c.grand
    } else {
        &c.petit
    }
}

pub(crate) fn entier(texte: &str, nom: Message) -> Result<i64, Message> {
    texte.trim().parse().map_err(|_| msg!("assistant.entier_attendu", champ = nom, recu = texte.trim()))
}

pub(crate) fn adr_module(champs: &Champs) -> Result<u8, Message> {
    let a = entier(&champs.adresse, msg!("assistant.champ.adresse"))?;
    u8::try_from(a).map_err(|_| msg!("assistant.adresse_hors_plage", adresse = a.to_string()))
}

/// Colonne de droite : (adresse, position) de l'essai « aller à ».
pub(crate) fn essai_position(champs: &Champs) -> Result<(u8, u8), Message> {
    let a = adr_module(champs)?;
    let pos = entier(&champs.position_essai, msg!("assistant.champ.position"))?;
    if !(0..=79).contains(&pos) {
        return Err(msg!("assistant.position_hors_plage", position = pos.to_string()));
    }
    Ok((a, pos as u8))
}

// ------------------------------------------------------------- Palinc.log
/// Une ligne au format de Palinc.log (colonnes de largeur fixe).
pub fn ligne_protocole(v: &ValeursProtocole, remarque: &str, quand: &DateHeure) -> String {
    format!(
        "{},{} ,{:>9},{:>3},{:>4},{:>3},{:>6},{:>6},{:<26}",
        quand.date_courte(),
        quand.heure_texte(),
        v.serie,
        v.type_module,
        v.adresse,
        v.pulses,
        v.i_repos,
        v.i_rot,
        remarque
    )
}

/// Latin-1, un caractère hors Latin-1 devient « ? » (comme errors="replace").
fn latin1(texte: &str) -> Vec<u8> {
    texte.chars().map(|c| u8::try_from(c as u32).unwrap_or(b'?')).collect()
}

/// Ajoute une ligne à Palinc.log (crée le fichier avec son en-tête), en
/// Latin-1 avec des fins de ligne CRLF, comme Palinc_Test.
pub fn ecrire_protocole(chemin: &Path, v: &ValeursProtocole, remarque: &str, quand: &DateHeure) -> io::Result<()> {
    if let Some(dossier) = chemin.parent() {
        fs::create_dir_all(dossier)?;
    }
    let nouveau = !chemin.exists();
    let mut f = OpenOptions::new().create(true).append(true).open(chemin)?;
    let mut octets = Vec::new();
    if nouveau {
        octets.extend(latin1(&tables().palinc.entete_protocole));
        octets.extend_from_slice(b"\r\n");
    }
    octets.extend(latin1(&ligne_protocole(v, remarque, quand)));
    octets.extend_from_slice(b"\r\n");
    f.write_all(&octets)
}

// ------------------------------------------------------------- assistant
impl Assistant {
    pub(crate) fn aller_page(&mut self, n: u8) {
        self.page = n;
        self.message = None;
    }

    /// Cette action modifierait-elle un module pour de bon ? Changement
    /// d'adresse, début de calibration (`CC`, effet inconnu), calibration.
    pub fn modifie_module(&self, action: Action, champs: &Champs) -> bool {
        action == Action::Suivant
            && match self.page {
                1 => champs.nouvelle_adresse.trim().parse::<i64>() != champs.adresse.trim().parse::<i64>(),
                3 => !self.calib_demarree,
                4 => true,
                _ => false,
            }
    }

    /// Message de la fenêtre (comme les boîtes de Palinc) + journal.
    pub fn signaler(&mut self, m: Message, consigner: Consigner) {
        consigner(m.clone(), Niveau::Erreur);
        self.message = Some(m);
    }

    fn message(&mut self, m: Message, ctx: &Contexte) {
        self.signaler(m, ctx.consigner);
    }

    fn reinit_procedure(&mut self) {
        self.calib_demarree = false;
        self.calib_validee = false;
        self.pulses1 = 0;
        self.pulses2 = 0;
    }

    fn abandon_calibration(&mut self, ctx: &Contexte) {
        if self.calib_demarree && !self.calib_validee {
            (ctx.consigner)(msg!("assistant.calibration_interrompue"), Niveau::Alerte);
        }
        self.reinit_procedure();
    }

    fn bus_pret<'b>(&mut self, bus: Option<&'b mut BusModules>, ctx: &Contexte) -> Option<&'b mut BusModules> {
        if bus.is_none() {
            self.message(msg!("assistant.pas_connecte"), ctx);
        }
        bus
    }

    /// Exécute une action. `bus` : None si le port n'est pas ouvert sur le
    /// bus des modules. Une erreur d'entrée-sortie (adaptateur débranché)
    /// remonte telle quelle ; les erreurs de saisie deviennent le message.
    pub fn executer(
        &mut self,
        action: Action,
        champs: &Champs,
        bus: Option<&mut BusModules>,
        ctx: &Contexte,
    ) -> io::Result<Maj> {
        let mut maj = Maj::default();
        match action {
            Action::Demarrer => {
                self.reinit_procedure();
                self.aller_page(1);
            }
            Action::Precedent => match self.page {
                1 => self.aller_page(0),
                2 => self.aller_page(1),
                3 => {
                    self.abandon_calibration(ctx);
                    self.aller_page(1);
                }
                // « Si PULSE hors limites, presser [Précédent] pour recalibrer » :
                // retour en 03, où [Suivant] relance la calibration
                4 => {
                    self.abandon_calibration(ctx);
                    self.aller_page(3);
                }
                _ => {}
            },
            Action::Suivant => match self.page {
                1 => self.suivant_01(champs, bus, ctx, &mut maj)?,
                3 => self.suivant_03(champs, bus, ctx)?,
                4 => self.suivant_04(champs, bus, ctx)?,
                _ => {}
            },
            Action::Redemarrer => {
                if self.page == 4 && self.calib_validee {
                    self.vers_protocole(champs, &mut maj);
                } else {
                    self.abandon_calibration(ctx);
                    self.aller_page(1);
                }
            }
            Action::Tourner => {
                if let Some(bus) = self.bus_pret(bus, ctx) {
                    match adr_module(champs) {
                        Ok(a) => self.tourner_bus(bus, a, &champs.nb_positions, courant_rotation(champs.grand), ctx)?,
                        Err(e) => self.message(e, ctx),
                    }
                }
            }
            Action::Pulse1 | Action::Pulse2 => {
                if let Some(bus) = self.bus_pret(bus, ctx) {
                    match adr_module(champs) {
                        Ok(a) => {
                            bus.impulsion(a)?;
                            if action == Action::Pulse1 {
                                self.pulses1 += 1;
                            } else {
                                self.pulses2 += 1;
                            }
                        }
                        Err(e) => self.message(e, ctx),
                    }
                }
            }
            Action::Pas | Action::Zero => {
                if let Some(bus) = self.bus_pret(bus, ctx) {
                    match adr_module(champs) {
                        Ok(a) => {
                            let m = if action == Action::Pas {
                                bus.pas(a)?;
                                msg!("assistant.pas", adresse = format!("{a:03}"))
                            } else {
                                bus.zero(a)?;
                                msg!("assistant.zero", adresse = format!("{a:03}"))
                            };
                            (ctx.consigner)(m, Niveau::Ok);
                        }
                        Err(e) => (ctx.consigner)(e, Niveau::Erreur),
                    }
                }
            }
            Action::Aller => {
                if let Some(bus) = self.bus_pret(bus, ctx) {
                    match essai_position(champs) {
                        Ok((a, pos)) => {
                            bus.aller(a, pos)?;
                            (ctx.consigner)(
                                msg!("assistant.aller", adresse = format!("{a:03}"), position = pos.to_string()),
                                Niveau::Ok,
                            );
                        }
                        Err(e) => (ctx.consigner)(e, Niveau::Erreur),
                    }
                }
            }
            Action::Lire => self.lire_module(champs, bus, ctx, &mut maj)?,
            Action::Reparer
            | Action::Sauvegarder
            | Action::Restaurer
            | Action::TableCalculee
            | Action::Tester
            | Action::LireBrut => self.message(msg!("reparer.par_le_controleur"), ctx),
            Action::Protocoler | Action::NePasProtocoler => {
                if action == Action::Protocoler {
                    if let Err(e) = ecrire_protocole(ctx.chemin_protocole, &champs.protocole, &champs.remarque, &ctx.quand) {
                        let chemin = ctx.chemin_protocole.display().to_string();
                        self.message(msg!("assistant.ecriture_impossible", chemin = chemin, erreur = e.to_string()), ctx);
                        return Ok(maj);
                    }
                    let chemin = ctx.chemin_protocole.display().to_string();
                    (ctx.consigner)(msg!("assistant.protocole_ajoute", chemin = chemin), Niveau::Ok);
                }
                self.reinit_procedure();
                self.aller_page(1);
            }
        }
        Ok(maj)
    }

    /// Fenêtre 01 : vérifie le module (réponse, nombre de positions), change
    /// son adresse si la case 6 diffère, puis le fait tourner (fenêtre 03).
    fn suivant_01(&mut self, champs: &Champs, bus: Option<&mut BusModules>, ctx: &Contexte, maj: &mut Maj) -> io::Result<()> {
        let Some(bus) = self.bus_pret(bus, ctx) else { return Ok(()) };
        let saisie = adr_module(champs).and_then(|a| {
            let n = entier(&champs.nouvelle_adresse, msg!("assistant.champ.nouvelle_adresse"))?;
            if !(0..=254).contains(&n) {
                return Err(msg!("assistant.nouvelle_adresse_hors_plage"));
            }
            Ok((a, n as u8))
        });
        let (a, n) = match saisie {
            Ok(v) => v,
            Err(e) => {
                self.message(e, ctx);
                return Ok(());
            }
        };
        let nb = champs.nb_positions.as_str();
        let Some(attendu) = type_par_positions(nb) else {
            self.message(msg!("assistant.nb_positions"), ctx);
            return Ok(());
        };
        let limite = courant_rotation(champs.grand);
        if n != a && !champs.confirme {
            maj.confirmer = Some(Confirmation {
                titre: msg!("assistant.confirmer.titre"),
                message: msg!("assistant.confirmer.message", ancienne = format!("{a:03}"), nouvelle = format!("{n:03}")),
            });
            return Ok(());
        }
        let i = bus.infos(a)?;
        if !i.repond() {
            self.message(msg!("assistant.ne_repond_pas", adresse = format!("{a:03}")), ctx);
            return Ok(());
        }
        let t = i.type_module;
        match t {
            Some(t) if t != attendu => {
                self.message(
                    msg!(
                        "assistant.type_different",
                        adresse = format!("{a:03}"),
                        annonce = decrire_type(Some(t)),
                        nb = nb,
                        attendu = attendu.to_string(),
                    ),
                    ctx,
                );
                return Ok(());
            }
            None => (ctx.consigner)(msg!("assistant.type_non_lu", adresse = format!("{a:03}")), Niveau::Alerte),
            _ => {}
        }
        let mut adr = a;
        if n != a {
            if bus.position(n)?.is_some() {
                self.message(msg!("assistant.adresse_occupee", adresse = format!("{n:03}")), ctx);
                return Ok(());
            }
            bus.changer_adresse(a, n)?;
            bus.attendre(PAUSE_MODULE);
            if bus.position(n)?.is_none() {
                self.message(
                    msg!("assistant.adresse_sans_reponse", nouvelle = format!("{n:03}"), ancienne = format!("{a:03}")),
                    ctx,
                );
                return Ok(());
            }
            (ctx.consigner)(
                msg!("assistant.adresse_changee", ancienne = format!("{a:03}"), nouvelle = format!("{n:03}")),
                Niveau::Ok,
            );
            adr = n;
        }
        (ctx.consigner)(
            msg!(
                "assistant.module_type_serie",
                adresse = format!("{adr:03}"),
                description = decrire_type(t),
                serie = format_serie(i.serie.as_deref()),
            ),
            Niveau::Ok,
        );
        self.tourner_bus(bus, adr, nb, limite, ctx)?;
        if adr != a {
            maj.module_retire = Some(a);
            maj.adresse = Some(adr.to_string());
            maj.nouvelle_adresse = Some(adr.to_string());
        }
        maj.module = Some(LigneModule::new(adr, t, i.position));
        maj.serie = Some(serie_decimale(i.serie.as_deref()));
        self.aller_page(3);
        Ok(())
    }

    /// Un tour presque complet : les palettes n'avancent que dans un sens,
    /// aller à « position - 1 » les fait toutes défiler.
    fn tourner_bus(&mut self, bus: &mut BusModules, a: u8, nb: &str, limite: &str, ctx: &Contexte) -> io::Result<()> {
        let Some(p) = bus.position(a)? else {
            self.message(msg!("assistant.ne_tourne_pas", adresse = format!("{a:03}")), ctx);
            return Ok(());
        };
        let Ok(nb) = nb.trim().parse::<i64>() else {
            self.message(msg!("assistant.nb_positions"), ctx);
            return Ok(());
        };
        let cible = (p as i64 - 1).rem_euclid(nb.max(1)) as u8;
        bus.aller(a, cible)?;
        (ctx.consigner)(
            msg!(
                "assistant.un_tour",
                adresse = format!("{a:03}"),
                depart = p.to_string(),
                cible = cible.to_string(),
                limite = limite,
            ),
            Niveau::Ok,
        );
        Ok(())
    }

    fn suivant_03(&mut self, champs: &Champs, bus: Option<&mut BusModules>, ctx: &Contexte) -> io::Result<()> {
        if self.calib_demarree {
            self.pulses1 = 0;
            self.aller_page(4);
            return Ok(());
        }
        let Some(bus) = self.bus_pret(bus, ctx) else { return Ok(()) };
        let a = match adr_module(champs) {
            Ok(a) => a,
            Err(e) => {
                self.message(e, ctx);
                return Ok(());
            }
        };
        bus.calibration_debut(a)?;
        (ctx.consigner)(msg!("assistant.calibration_demarree", adresse = format!("{a:03}")), Niveau::Alerte);
        self.calib_demarree = true;
        Ok(())
    }

    fn suivant_04(&mut self, champs: &Champs, bus: Option<&mut BusModules>, ctx: &Contexte) -> io::Result<()> {
        let Some(bus) = self.bus_pret(bus, ctx) else { return Ok(()) };
        let saisie = adr_module(champs).and_then(|a| {
            let pos = entier(&champs.position_calib, msg!("assistant.champ.position_calib"))?;
            let nbmax = entier(&champs.nb_positions, msg!("assistant.champ.nb_positions"))?;
            if !(0..nbmax).contains(&pos) {
                return Err(msg!(
                    "assistant.position_calib_hors_plage",
                    position = pos.to_string(),
                    max = (nbmax - 1).to_string(),
                ));
            }
            Ok((a, pos as u8))
        });
        let (a, pos) = match saisie {
            Ok(v) => v,
            Err(e) => {
                self.message(e, ctx);
                return Ok(());
            }
        };
        bus.calibration_valider(a, pos)?;
        bus.attendre(PAUSE_MODULE);
        let Some(lu) = bus.position(a)? else {
            self.message(msg!("assistant.ne_repond_pas", adresse = format!("{a:03}")), ctx);
            return Ok(());
        };
        (ctx.consigner)(
            msg!("assistant.calibration_enregistree", adresse = format!("{a:03}"), lu = lu.to_string()),
            if lu == pos { Niveau::Ok } else { Niveau::Alerte },
        );
        if lu != pos {
            self.message(msg!("assistant.position_lue_differente", lu = lu.to_string(), position = pos.to_string()), ctx);
        }
        bus.aller(a, 0)?;
        (ctx.consigner)(msg!("assistant.retour_zero", adresse = format!("{a:03}")), Niveau::Ok);
        self.calib_validee = true;
        self.pulses2 = 0;
        self.page = 4; // le message éventuel reste affiché
        Ok(())
    }

    /// Fenêtre 05 : valeurs du protocole préremplies.
    fn vers_protocole(&mut self, champs: &Champs, maj: &mut Maj) {
        let nb = champs.nb_positions.as_str();
        let n = self.pulses2;
        let hors = limites_pulses(nb).is_some_and(|(min, max)| !(min..=max).contains(&n));
        maj.protocole = Some(ValeursProtocole {
            serie: champs.serie.clone(),
            type_module: type_par_positions(nb).map(|t| t.to_string()).unwrap_or_default(),
            adresse: champs.adresse.clone(),
            pulses: n.to_string(),
            i_repos: champs.i_repos.clone(),
            i_rot: champs.i_rot.clone(),
        });
        maj.remarque = Some(if hors { "Pulses hors limites" } else { "OK" }.into());
        self.aller_page(5);
    }

    /// [?] : lit type, numéro de série et position du module.
    fn lire_module(&mut self, champs: &Champs, bus: Option<&mut BusModules>, ctx: &Contexte, maj: &mut Maj) -> io::Result<()> {
        let Some(bus) = self.bus_pret(bus, ctx) else { return Ok(()) };
        let a = match adr_module(champs) {
            Ok(a) => a,
            Err(e) => {
                self.message(e, ctx);
                return Ok(());
            }
        };
        let i = bus.infos(a)?;
        if !i.repond() {
            self.message(msg!("assistant.ne_repond_pas", adresse = format!("{a:03}")), ctx);
            return Ok(());
        }
        let txt = msg!(
            "assistant.infos_module",
            adresse = format!("{a:03}"),
            position = i.position.map_or("None".into(), |p| p.to_string()),
            description = decrire_type(i.type_module),
            serie = format_serie(i.serie.as_deref()),
            version = format_version(i.version.as_deref()),
        );
        (ctx.consigner)(txt.clone(), Niveau::Ok);
        self.message = None;
        maj.info_module = Some(txt);
        maj.module = Some(LigneModule::new(a, i.type_module, i.position));
        maj.position_essai = i.position.map(|p| p.to_string());
        maj.serie = Some(serie_decimale(i.serie.as_deref()));
        maj.nb_positions = i.type_module.and_then(positions_par_type);
        maj.nouvelle_adresse = Some(a.to_string());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_palinc() {
        assert_eq!(type_par_positions("62"), Some(2));
        assert_eq!(type_par_positions("2"), Some(0));
        assert_eq!(positions_par_type(1).as_deref(), Some("40"));
        assert_eq!(limites_pulses("40"), Some((8, 12)));
        assert_eq!(limites_pulses("2"), None);
        assert_eq!(courant_rotation(true), "< 170");
        assert_eq!(courant_rotation(false), "< 110");
    }
}
