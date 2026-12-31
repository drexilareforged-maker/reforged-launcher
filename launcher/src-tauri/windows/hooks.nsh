; Supreme Commander Reforged's own steps (SupCom 64's until 2026-11-30) in Tauri's NSIS installer (tauri.conf.json bundle.windows.nsis.installerHooks).
;
; The uninstaller deletes the files the installer put there. The launcher also writes inside its own folder: the
; downloads (engines\: FAF's game code, Microsoft's shader compiler, any engine installed from Settings, each with
; its kept archive), the map catalog (launcher\cache), the launcher's settings, the launch sessions and
; play\paths.lua, and (step 6) the game build and the updates' downloads from our server (releases\, launcher\downloads).
; Those go too only when the
; player ticks the uninstaller's "Delete the application data" box; without it they stay, so that installing again
; uses them as they are (several hundred MB are not downloaded twice).
;
; Only inside this install's own folder, and only when it is ours: its engine manifests and play\init_play.lua are
; still there (this runs before the installer's own files are deleted). The player's game, replays, saved games,
; maps and mods live elsewhere and are never touched.

!macro NSIS_HOOK_PREUNINSTALL
  ; (the sign-in to our server, step 6: a token, never kept past an uninstall)
  Delete "$INSTDIR\launcher\account.json"
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} ${FileExists} "$INSTDIR\launcher\engines\fa-remaster-fork.json"
  ${AndIf} ${FileExists} "$INSTDIR\play\init_play.lua"
    DetailPrint "Removing the launcher's downloads and its own files in $INSTDIR"
    RMDir /r "$INSTDIR\engines"
    RMDir /r "$INSTDIR\launcher\cache"
    RMDir /r "$INSTDIR\play\sessions"
    Delete "$INSTDIR\launcher\settings.json"
    Delete "$INSTDIR\play\paths.lua"
    ; (step 6: the game build and the updates' downloads, fetched from our server; the shader compiler is placed
    ; beside the game's program, in releases\play)
    RMDir /r "$INSTDIR\releases"
    RMDir /r "$INSTDIR\launcher\downloads"
  ${EndIf}
!macroend

; Before the installer puts the new program in place. Its next step asks Windows which programs have the launcher's
; program open and gives up at once ("Insufficient permissions to close ...") when one of them may not be closed.
; Windows itself is such a one for about a tenth of a second: its inventory of the installed programs opens a program
; shortly after it was installed or closed. That moment is waited out here: a look every quarter of a second, ten
; seconds or so at most. A launcher that is still open is not waited for (the next step closes it), and a program that holds
; the file for good gets the installer's own message after the ten seconds.
!macro NSIS_HOOK_PREINSTALL
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  StrCpy $4 0
  reforged_file_look:
    StrCpy $3 0
    !insertmacro RestartManager_StartSession $5
    ${If} $5 != ""
      !insertmacro RestartManager_RegisterFile $5 "$INSTDIR\${MAINBINARYNAME}.exe"
      ${If} $0 = 0
        System::Call 'RSTRTMGR::RmGetList(p r5, *i .r1, *i .r2, p 0, *i .r3) i .r0'
        ${If} $0 <> ${ERROR_MORE_DATA}
          StrCpy $3 0
        ${EndIf}
      ${EndIf}
      !insertmacro RestartManager_EndSession $5
    ${EndIf}
    IntOp $3 $3 & ${RmRebootReasonPermissionDenied}
    ${If} $3 <> 0
    ${AndIf} $4 < 32
      IntOp $4 $4 + 1
      Sleep 250
      Goto reforged_file_look
    ${EndIf}
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
!macroend
