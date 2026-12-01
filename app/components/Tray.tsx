"use client";
import { Menu, MenuItem, PredefinedMenuItem } from "@tauri-apps/api/menu";
import { getVersion, getName } from "@tauri-apps/api/app";
import { TrayIcon, type TrayIconOptions } from "@tauri-apps/api/tray";
import {useCallback, useEffect, useRef} from "react";
import {resolveResource} from "@tauri-apps/api/path";
import {useAppSelector} from "@/app/lib/hook";
import {receiverStart, receiverStop} from "@/app/lib/server";
import {invokeCommand} from "@/app/lib/commands";
import {persistRunningStateAndRelaunch} from "@/app/lib/relaunch";

const TRAY_ID = 'bounce';

const Tray = () => {
    const running = useAppSelector((state) => state.main.running)
    // Mirror running into a ref so the tray menu's Relaunch action always
    // reads the current value, even if it runs against a stale menu closure
    // (the menu is rebuilt async when `running` changes).
    const runningRef = useRef(running)
    useEffect(() => {
        runningRef.current = running
    }, [running])

    const getTrayById = useCallback(() => {
        return TrayIcon.getById(TRAY_ID);
    }, []);

    const show = useCallback(async () => {
        await invokeCommand('show_window');
    }, []);

    // Reads runningRef instead of `running` so this callback keeps a stable
    // identity. The mount-only tray creation effect depends on it.
    const getTrayMenu = useCallback(async () => {
        const version = await getVersion();
        const name = await getName();

        const items = await Promise.all([
            MenuItem.new({
                text: runningRef.current
                    ? 'Stop'
                    : 'Start',
                action: () => runningRef.current ? receiverStop() : receiverStart(),
            }),
            MenuItem.new({
                text: `Show window`,
                action: show,
            }),
            PredefinedMenuItem.new({ item: "Separator" }),
            MenuItem.new({
                text: `${name} v${version}`,
                enabled: false,
            }),
            MenuItem.new({
                text: `Relaunch`,
                action: () => persistRunningStateAndRelaunch(runningRef.current),
            }),
            MenuItem.new({
                text: `Exit`,
                action: () => invokeCommand('request_exit'),
            }),
        ]);

        return Menu.new({ items });
    }, [show]);

    const createTrayIcon = useCallback(async () => {

        const tray = await getTrayById();
        const version = await getVersion();
        const name = await getName();

        if (tray) return;

        const menu = await getTrayMenu();

        const iconPath = "icons/icon.ico";
        // const icon = await defaultWindowIcon() ?? undefined;
        const icon = await resolveResource(iconPath) ?? undefined;

        const options: TrayIconOptions = {
            menu,
            icon,
            id: TRAY_ID,
            tooltip: `${name} v${version}`,
            iconAsTemplate: true,
            menuOnLeftClick: true,
        };

        return TrayIcon.new(options);
    }, [getTrayById, getTrayMenu]);

    const updateTrayMenu = useCallback(async () => {
        const tray = await getTrayById();

        if (!tray) return;

        const menu = await getTrayMenu();

        await tray.setMenu(menu);
    }, [getTrayById, getTrayMenu]);

    useEffect(() => {
        createTrayIcon().finally();
    }, [createTrayIcon]);

    useEffect(() => {
        updateTrayMenu();
    }, [running, updateTrayMenu]);

    return <></>;
};

export default Tray;
