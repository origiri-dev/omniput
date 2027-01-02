# NixOS module: installs omniput system-wide, opens the firewall, and
# optionally runs `omniput-daemon` and its modules as systemd user services.
self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.omniput;
  inherit (lib)
    literalExpression
    mkEnableOption
    mkIf
    mkMerge
    mkOption
    optional
    types
    ;

  mkUserService =
    {
      description,
      exec,
      partOf,
      after,
      wantedBy,
    }:
    {
      inherit
        description
        wantedBy
        partOf
        after
        ;
      enableDefaultPath = false;
      unitConfig = {
        StartLimitIntervalSec = 120;
        StartLimitBurst = 25;
      };
      serviceConfig = {
        Type = "simple";
        ExecStart = exec;
        Restart = "on-failure";
        RestartSec = 2;
      };
    };

  mkSessionModule =
    description: exec:
    mkUserService {
      inherit description exec;
      wantedBy = [ "graphical-session.target" ];
      partOf = [ "graphical-session.target" ];
      after = [
        "graphical-session.target"
        "omniput.service"
      ];
    };

  mkDaemonModule =
    description: exec:
    mkUserService {
      inherit description exec;
      wantedBy = [ "omniput.service" ];
      partOf = [ "omniput.service" ];
      after = [ "omniput.service" ];
    };
in
{
  options.programs.omniput = {
    enable = mkEnableOption "omniput (keyboard and mouse sharing)";

    package = mkOption {
      type = types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.omniput;
      defaultText = literalExpression "omniput.packages.\${system}.omniput";
      description = ''
        The omniput package installed system-wide (`omniput` and
        `omniput-daemon` side by side, as `omniput service install` expects).
        With home-manager's `services.omniput`, the user service uses its own
        `daemonPackage` instead.
      '';
    };

    openFirewall = mkOption {
      type = types.bool;
      default = false;
      description = ''
        Open the UDP port omniput listens on, and UDP 5353 for finding PCs
        on the local network (mDNS).
      '';
    };

    port = mkOption {
      type = types.port;
      default = 24950;
      description = "UDP port omniput listens on (must match the daemon's listen address).";
    };

    systemd = {
      enable = mkEnableOption "the `omniput-daemon` systemd user service in `graphical-session.target`";
    };

    clipboard = {
      enable = mkOption {
        type = types.bool;
        default = cfg.systemd.enable;
        defaultText = literalExpression "config.programs.omniput.systemd.enable";
        description = "Whether to run `omniput-clipboard` alongside `omniput-daemon`.";
      };
    };

    gui = {
      enable = mkEnableOption "the `omniput-gui` tray and status UI user service (minimized to tray)";
    };

    overlay = {
      enable = mkEnableOption "the `omniput-overlay` radial menu overlay user service";
    };

    ref = {
      enable = mkEnableOption "the `omniput-ref` floating reference image pinboard user service";
    };

    drop = {
      enable = mkEnableOption "the `omniput-drop` overlay-based peer file drop user service";
    };

    inputd = {
      enable = mkEnableOption "uinput access and user service for `omniput-inputd` (users in the `input` group)";
    };

    tablet = {
      enable = mkEnableOption "the `omniput-tablet` button/ring remapper and overlay bridge user service";
    };
  };

  config = mkMerge [
    (mkIf cfg.enable {
      environment.systemPackages = [ cfg.package ];

      networking.firewall.allowedUDPPorts =
        optional cfg.openFirewall cfg.port ++ optional cfg.openFirewall 5353;

      systemd.user.services = mkIf cfg.systemd.enable {
        omniput = mkUserService {
          description = "omniput input sharing daemon";
          exec = "${cfg.package}/bin/omniput-daemon";
          wantedBy = [ "graphical-session.target" ];
          partOf = [ "graphical-session.target" ];
          after = [ "graphical-session.target" ];
        };

        omniput-clipboard = mkIf cfg.clipboard.enable (
          mkDaemonModule "omniput clipboard sharing module" "${cfg.package}/bin/omniput-clipboard"
        );

        omniput-gui = mkIf cfg.gui.enable (
          mkSessionModule "omniput tray and status GUI" "${cfg.package}/bin/omniput-gui --minimized"
        );

        omniput-overlay = mkIf cfg.overlay.enable (
          mkSessionModule "omniput radial menu overlay module" "${cfg.package}/bin/omniput-overlay"
        );

        omniput-ref = mkIf cfg.ref.enable (
          mkSessionModule "omniput floating reference image pinboard module" "${cfg.package}/bin/omniput-ref"
        );

        omniput-drop = mkIf cfg.drop.enable (
          mkSessionModule "omniput overlay-based peer file drop module" "${cfg.package}/bin/omniput-drop"
        );

        omniput-inputd = mkIf cfg.inputd.enable (
          mkDaemonModule "omniput Linux local keyboard remap host" "${cfg.package}/bin/omniput-inputd"
        );

        omniput-tablet = mkIf cfg.tablet.enable (
          mkDaemonModule "omniput tablet button/ring remapper and overlay bridge" "${cfg.package}/bin/omniput-tablet"
        );
      };
    })
    (mkIf cfg.inputd.enable {
      hardware.uinput.enable = true;
      services.udev.extraRules = ''
        KERNEL=="uinput", GROUP="input", MODE="0660", OPTIONS+="static_node=uinput"
      '';
    })
  ];
}
