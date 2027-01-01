# Dest-eval: HB-1 surmount-1 modernize facts. Token surmount-1-modernize-ok.
# Named dest dest-eval contracts:
# shared_host_base_imported_by_mail_vps_and_surmount_2
# shared_host_base_imports_four_disable_modules
# mail_vps_cpu_is_x86_64_v3
# surmount_2_cpu_is_x86_64_v4
# pre_switch_check_disabled_on_surmount_2_only
# stalwart_webui_is_2_3_0
# stalwart_cold_backup_tool_present
# stalwart_cold_backup_dest_is_scoped
#
# Reads host, package, flake, Cargo.toml, and cold-backup lib source
# text. Does not instantiate dest or mail-vps toplevel.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
#
# Instantiate only. Do not dest-build dest ci. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
}:
let
  _flake = flake;
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  mailHostText = builtins.readFile ../hosts/mail-vps/configuration.nix;
  destHostText = builtins.readFile ../hosts/surmount-2/configuration.nix;
  cpuModuleText = builtins.readFile ../modules/mail-host-cpu.nix;
  webuiText = builtins.readFile ../nix/packages/stalwart-webui.nix;
  flakeText = builtins.readFile ../flake.nix;
  cargoTomlText = builtins.readFile ../Cargo.toml;

  sharedPath = ../nix/shared-host-base.nix;
  sharedExists = builtins.pathExists sharedPath;
  sharedText = if sharedExists then builtins.readFile sharedPath else "";

  fourDisableModules = [
    "mail-vps-disable-toothspin.nix"
    "mail-vps-disable-home-assistant.nix"
    "mail-vps-disable-cinnamon.nix"
    "headless-hermetic.nix"
  ];

  hostImportsDisableDirectly =
    text: builtins.any (name: hasInfix ("../../nix/" + name) text) fourDisableModules;

  sharedImportsFour =
    sharedExists && builtins.all (name: hasInfix name sharedText) fourDisableModules;

  preSwitchCheck = "system/activation/pre-switch-check.nix";

  mailImportsShared = hasInfix "nix/shared-host-base.nix" mailHostText;
  destImportsShared = hasInfix "nix/shared-host-base.nix" destHostText;

  mailHasV4 = hasInfix "x86-64-v4" mailHostText;
  mailHasV4Assign = hasInfix ''mailHostCpu.arch = "x86-64-v4"'' mailHostText;
  mailHasArchAssign = hasInfix "mailHostCpu.arch =" mailHostText;
  mailHasV3Assign = hasInfix ''mailHostCpu.arch = "x86-64-v3"'' mailHostText;
  cpuDefaultIsV3 = hasInfix ''default = "x86-64-v3"'' cpuModuleText;

  destHasV4Assign = hasInfix ''mailHostCpu.arch = "x86-64-v4"'' destHostText;

  destDisablesPreSwitch = hasInfix preSwitchCheck destHostText;
  mailDisablesPreSwitch = hasInfix preSwitchCheck mailHostText;
  sharedDisablesPreSwitch = hasInfix preSwitchCheck sharedText;

  webuiIs230 = hasInfix ''version = "2.3.0"'' webuiText;
  webuiStill220 = hasInfix ''version = "2.2.0"'' webuiText;

  flakeHasColdBackupAttr = hasInfix "surmount-stalwart-cold-backup =" flakeText;
  cargoHasColdBackupMember = hasInfix ''"crates/surmount-stalwart-cold-backup"'' cargoTomlText;
  coldBackupLibText = builtins.readFile ../crates/surmount-stalwart-cold-backup/src/lib.rs;
  defaultDestIsLiveStore = hasInfix ''DEFAULT_BACKUP_DEST: &str = "/mnt/hdd/backups/stalwart-mail/live-store"'' coldBackupLibText;
  defaultDestIsParentConst = hasInfix ''DEFAULT_BACKUP_DEST: &str = "/mnt/hdd/backups/stalwart-mail";'' coldBackupLibText;

  shared_host_base_imported_by_mail_vps_and_surmount_2 = mailImportsShared && destImportsShared;

  shared_host_base_imports_four_disable_modules =
    sharedImportsFour
    && !(hostImportsDisableDirectly mailHostText)
    && !(hostImportsDisableDirectly destHostText);

  mail_vps_cpu_is_x86_64_v3 =
    !mailHasV4 && !mailHasV4Assign && cpuDefaultIsV3 && (!mailHasArchAssign || mailHasV3Assign);

  surmount_2_cpu_is_x86_64_v4 = destHasV4Assign;

  pre_switch_check_disabled_on_surmount_2_only =
    destDisablesPreSwitch && !mailDisablesPreSwitch && !sharedDisablesPreSwitch;

  stalwart_webui_is_2_3_0 = webuiIs230 && !webuiStill220;

  stalwart_cold_backup_tool_present = flakeHasColdBackupAttr && cargoHasColdBackupMember;

  stalwart_cold_backup_dest_is_scoped = defaultDestIsLiveStore && !defaultDestIsParentConst;
in
if !shared_host_base_imported_by_mail_vps_and_surmount_2 then
  throw "shared_host_base_imported_by_mail_vps_and_surmount_2: hosts/mail-vps/configuration.nix and hosts/surmount-2/configuration.nix must import nix/shared-host-base.nix"
else if !shared_host_base_imports_four_disable_modules then
  throw "shared_host_base_imports_four_disable_modules: nix/shared-host-base.nix must import mail-vps-disable-toothspin.nix, mail-vps-disable-home-assistant.nix, mail-vps-disable-cinnamon.nix, and headless-hermetic.nix; neither host file may import those four directly"
else if !mail_vps_cpu_is_x86_64_v3 then
  throw "mail_vps_cpu_is_x86_64_v3: mail-vps mailHostCpu arch must be x86-64-v3 (default; no dest x86-64-v4 on mail-vps)"
else if !surmount_2_cpu_is_x86_64_v4 then
  throw ''surmount_2_cpu_is_x86_64_v4: dest mailHostCpu.arch must be "x86-64-v4"''
else if !pre_switch_check_disabled_on_surmount_2_only then
  throw "pre_switch_check_disabled_on_surmount_2_only: dest host disabledModules must contain system/activation/pre-switch-check.nix; shared-host-base and the mail-vps host file must not"
else if !stalwart_webui_is_2_3_0 then
  throw "stalwart_webui_is_2_3_0: nix/packages/stalwart-webui.nix version must be 2.3.0"
else if !stalwart_cold_backup_tool_present then
  throw "stalwart_cold_backup_tool_present: flake package attr surmount-stalwart-cold-backup must exist and crates/surmount-stalwart-cold-backup must be a workspace member"
else if !stalwart_cold_backup_dest_is_scoped then
  throw "stalwart_cold_backup_dest_is_scoped: DEFAULT_BACKUP_DEST must be /mnt/hdd/backups/stalwart-mail/live-store and must not be /mnt/hdd/backups/stalwart-mail"
else
  "surmount-1-modernize-ok"
