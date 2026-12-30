// Launcher 0.18.3: every failure the launcher can name, by its code. The Rust side returns errors as "RF-NNN|detail"
// (the detail: the technical words, kept for the report), so the page never guesses from English text.
// Each code: its title, one plain sentence on what it means, one line of what to try, and the problem window's
// "Things to check" (3 to 6 steps, cheapest first), in English and Russian. In a step, {name} is a fact of this PC
// (problems.js fills them: the launcher's folder, the game's program, the drive and its free space, the antivirus, the
// certificate seen in our server's place, the shader compiler's address); one unknown here reads as the words in FALLBACK.
// The page's language: (window.I18N && I18N.lang) || "en". The words of the problem and Report windows and of the dock's
// error states are here too (WORDS), so they need no translation pass.
window.RF_ERRORS = (() => {
  const S202 = {
    en: [
      "Check that websites open.",
      "A VPN or proxy on: turn it off and Try again. None on: some networks and providers block our server, so try a VPN or another network (a phone hotspot).",
      "Allow \"Supreme Commander Reforged\" in Windows Firewall and in your antivirus's firewall{av}.",
      "Try again.",
      "Report: the report tests each route and tells us where it stops.",
    ],
    ru: [
      "Проверьте, открываются ли сайты.",
      "Если включён VPN или прокси, отключите его и нажмите «Повторить». Если нет: некоторые сети и провайдеры блокируют наш сервер, попробуйте VPN или другую сеть (раздачу с телефона).",
      "Разрешите «Supreme Commander Reforged» в брандмауэре Windows и в сетевом экране антивируса{av}.",
      "Нажмите «Повторить».",
      "«Сообщить»: отчёт проверит каждый путь и покажет, где связь обрывается.",
    ],
  };
  const S404 = {
    en: [
      "Open your antivirus's quarantine{av}.",
      "Restore moho64ui.exe from {exeDir}.",
      "Add the launcher's folder{launcherAt} to the exclusions. The game is open source and unsigned for now, so some antivirus programs flag new builds.",
      "Try again: if the file is gone, the launcher downloads it again.",
      "Report if it vanishes again.",
    ],
    ru: [
      "Откройте карантин антивируса{av}.",
      "Восстановите moho64ui.exe в {exeDir}.",
      "Добавьте папку лаунчера{launcherAt} в исключения. Игра с открытым кодом и пока без цифровой подписи, поэтому некоторые антивирусы помечают новые сборки.",
      "Нажмите «Повторить»: если файла нет, лаунчер скачает его заново.",
      "«Сообщить», если файл пропадёт снова.",
    ],
  };
  const S502 = {
    en: [
      "Update the graphics driver (from the NVIDIA, AMD or Intel site).",
      "Try a window instead of full screen (Settings, Display).",
      "Allow moho64ui.exe in your antivirus{av}.",
      "Restart the PC once.",
      "Report, with logs ticked: the game's log shows where it stopped.",
    ],
    ru: [
      "Обновите драйвер видеокарты (с сайта NVIDIA, AMD или Intel).",
      "Попробуйте оконный режим вместо полного экрана (Настройки, Экран).",
      "Разрешите moho64ui.exe в антивирусе{av}.",
      "Перезагрузите ПК.",
      "«Сообщить» с отмеченными логами: лог игры покажет, где она остановилась.",
    ],
  };
  return {
    "RF-101": { area: "game",
      en: { title: "Forged Alliance not found", mean: "The launcher found no copy of Supreme Commander: Forged Alliance on this PC. It looked for Steam, GOG and disc copies (bin\\SupremeCommander.exe or bin\\ForgedAlliance.exe).{why}",
        tryit: "Settings, Your game: Browse, and pick the game's program (or paste its folder).",
        steps: ["Forged Alliance must be installed (the original Supreme Commander alone isn't enough).",
          "Steam: Library, Supreme Commander: Forged Alliance, Install.",
          "GOG, or a disc copy (retail or localised, any language): Settings, Your game, Browse, then pick bin\\SupremeCommander.exe or bin\\ForgedAlliance.exe in the game's folder. You can also paste the game's folder or its bin folder (Shift + right click, Copy as path).",
          "The folder must hold the game's data: gamedata with units.scd, textures.scd and the other .scd files. A copy with only the program, or a trimmed \"repack\", is not enough.",
          "Try again."] },
      ru: { title: "Forged Alliance не найдена", mean: "Лаунчер не нашёл на этом ПК Supreme Commander: Forged Alliance. Он искал копии Steam, GOG и с диска (bin\\SupremeCommander.exe или bin\\ForgedAlliance.exe).{why}",
        tryit: "Настройки, «Ваша игра»: нажмите «Обзор…» и выберите программу игры (или вставьте её папку).",
        steps: ["Нужна установленная Forged Alliance (одной оригинальной Supreme Commander недостаточно).",
          "Steam: Библиотека, Supreme Commander: Forged Alliance, Установить.",
          "GOG или копия с диска (коробочная или локализованная, на любом языке): Настройки, «Ваша игра», «Обзор…», затем выберите bin\\SupremeCommander.exe или bin\\ForgedAlliance.exe в папке игры. Можно вставить и папку игры или её папку bin (Shift + правый щелчок, «Копировать как путь»).",
          "В папке должны быть данные игры: gamedata с файлами units.scd, textures.scd и другими .scd. Копии с одной только программой и урезанных «репаков» недостаточно.",
          "Нажмите «Повторить»."] } },
    "RF-102": { area: "game",
      en: { title: "Game files missing", mean: "Forged Alliance was found, but files the game needs are missing from its folder (listed below).{why}",
        tryit: "Repair the game (Steam: Verify integrity of game files; a disc copy: run its installer again), then Try again.",
        steps: ["Steam: right-click Forged Alliance, Properties, Installed Files, Verify integrity of game files.",
          "GOG Galaxy: Manage installation, Verify / Repair.",
          "Disc copy: run its installer again (Repair) and install the game's official patches. Other copies: reinstall; trimmed \"repack\" copies miss files the game needs.",
          "Try again. The missing files are listed above."] },
      ru: { title: "Не хватает файлов игры", mean: "Forged Alliance найдена, но в её папке нет файлов, нужных игре (список ниже).{why}",
        tryit: "Восстановите игру (Steam: проверка файлов; диск: установщик ещё раз) и нажмите «Повторить».",
        steps: ["Steam: правой кнопкой по Forged Alliance, Свойства, Установленные файлы, Проверить целостность файлов игры.",
          "GOG Galaxy: Управление установкой, Проверить / Восстановить.",
          "Копия с диска: запустите её установщик ещё раз (Восстановить) и установите официальные патчи игры. Другие копии: переустановите игру; в урезанных «репаках» нет файлов, нужных игре.",
          "Нажмите «Повторить». Недостающие файлы перечислены выше."] } },
    "RF-104": { area: "game",
      en: { title: "This copy of the game can't be used", mean: "The launcher found a copy{foundAt}, but it can't be used: {why}",
        tryit: "Settings, Your game: Browse, and pick the program of the full Forged Alliance copy.",
        steps: ["Choose the folder of the full game: it holds bin, gamedata, maps, movies and sounds.",
          "Steam: Library, Supreme Commander: Forged Alliance, Install. GOG Galaxy: install Forged Alliance.",
          "Disc copy (retail or localised): install it from the disc, add the official patches, then Settings, Your game, Browse, and pick bin\\ForgedAlliance.exe.",
          "The launcher never copies or changes the game: it only reads the folder you choose.",
          "Try again."] },
      ru: { title: "Эту копию игры нельзя использовать", mean: "Лаунчер нашёл копию{foundAt}, но использовать её нельзя: {why}",
        tryit: "Настройки, «Ваша игра»: нажмите «Обзор…» и выберите программу полной копии Forged Alliance.",
        steps: ["Выберите папку полной игры: в ней есть bin, gamedata, maps, movies и sounds.",
          "Steam: Библиотека, Supreme Commander: Forged Alliance, Установить. GOG Galaxy: установите Forged Alliance.",
          "Копия с диска (коробочная или локализованная): установите её с диска, добавьте официальные патчи, затем Настройки, «Ваша игра», «Обзор…» и выберите bin\\ForgedAlliance.exe.",
          "Лаунчер никогда не копирует и не меняет игру: он только читает выбранную вами папку.",
          "Нажмите «Повторить»."] } },
    "RF-103": { area: "game",
      en: { title: "Game folder can't be read", mean: "A game folder is set, but the launcher can't read it (permissions, or its drive isn't there).",
        tryit: "Choose the folder again in Settings; run the game once from Steam.",
        steps: ["Check that the drive with the game is connected{gameAt}.",
          "Settings, Your game: choose the folder again (the one that holds bin\\SupremeCommander.exe or bin\\ForgedAlliance.exe).",
          "Steam: start Forged Alliance once from Steam, then close it.",
          "Try again."] },
      ru: { title: "Нет доступа к папке игры", mean: "Папка игры указана, но лаунчер не может её прочитать (нет прав, или диск отключён).",
        tryit: "Выберите папку заново в настройках; запустите игру один раз из Steam.",
        steps: ["Проверьте, что диск с игрой подключён{gameAt}.",
          "Настройки, «Ваша игра»: выберите папку заново (ту, где есть bin\\SupremeCommander.exe или bin\\ForgedAlliance.exe).",
          "Steam: запустите Forged Alliance один раз из Steam и закройте.",
          "Нажмите «Повторить»."] } },
    "RF-201": { area: "connection",
      en: { title: "No internet", mean: "No server's name could be looked up: this PC seems to be offline.",
        tryit: "Check the connection, then Try again.",
        steps: ["Check that websites open in your browser.",
          "Restart the router, or connect to another network.",
          "A VPN, proxy or \"internet security\" filter on: turn it off for a moment.",
          "Try again.",
          "Report: Save to file works offline too."] },
      ru: { title: "Нет интернета", mean: "Не удалось найти ни один сервер по имени: похоже, ПК не в сети.",
        tryit: "Проверьте подключение и нажмите «Повторить».",
        steps: ["Проверьте, открываются ли сайты в браузере.",
          "Перезагрузите роутер или подключитесь к другой сети.",
          "Если включены VPN, прокси или сетевой фильтр, ненадолго отключите их.",
          "Нажмите «Повторить».",
          "«Сообщить»: отчёт можно сохранить в файл и без интернета."] } },
    "RF-202": { area: "connection",
      en: { title: "Server out of reach", mean: "Our server didn't answer on any route (the server itself, the website, GitHub).",
        tryit: "Your network may block it: try another network or a VPN, then Report.", steps: S202.en },
      ru: { title: "Сервер недоступен", mean: "Наш сервер не ответил ни по одному пути (сам сервер, сайт, GitHub).",
        tryit: "Возможно, сеть его блокирует: попробуйте другую сеть или VPN, затем «Сообщить».", steps: S202.ru } },
    "RF-203": { area: "connection",
      en: { title: "Connection intercepted", mean: "Something between this PC and our server opens the secure connection: the certificate seen isn't ours.",
        tryit: "Turn off \"scan encrypted connections\" for the launcher, then Report.",
        steps: ["Something on this PC or network opens secure connections. We saw a certificate from {issuer}.",
          "In that antivirus, turn off \"scan encrypted connections\" (HTTPS scanning), or add the launcher to its exclusions.",
          "On a work or school network, try another network.",
          "Try again.",
          "Report."] },
      ru: { title: "Соединение перехвачено", mean: "Что-то между ПК и нашим сервером вскрывает защищённое соединение: увиденный сертификат не наш.",
        tryit: "Отключите для лаунчера «проверку защищённых соединений», затем «Сообщить».",
        steps: ["Что-то на этом ПК или в сети вскрывает защищённые соединения. Мы видели сертификат от {issuer}.",
          "В этом антивирусе отключите «проверку защищённых соединений» (HTTPS-сканирование) или добавьте лаунчер в исключения.",
          "В рабочей или учебной сети попробуйте другую сеть.",
          "Нажмите «Повторить».",
          "Нажмите «Сообщить»."] } },
    "RF-204": { area: "connection",
      en: { title: "Secure connection failed", mean: "The secure connection to our server failed for another reason (an expired certificate, or this PC's clock).",
        tryit: "Try again; if it repeats, Report.",
        steps: ["Check this PC's date and time (Windows Settings, Time & language, Set time automatically).",
          "Turn off a VPN, proxy or \"internet security\" filter for a moment.",
          "Try again.",
          "Report."] },
      ru: { title: "Сбой защищённой связи", mean: "Защищённое соединение с сервером не удалось по другой причине (просроченный сертификат или часы ПК).",
        tryit: "Нажмите «Повторить»; если повторится, «Сообщить».",
        steps: ["Проверьте дату и время на ПК (Параметры Windows, Время и язык, Установить время автоматически).",
          "Ненадолго отключите VPN, прокси или сетевой фильтр.",
          "Нажмите «Повторить».",
          "Нажмите «Сообщить»."] } },
    "RF-205": { area: "connection",
      en: { title: "Server busy", mean: "Our server answered, but it is busy or under maintenance.",
        tryit: "Try again in a few minutes.",
        steps: ["Wait a few minutes: maintenance is usually short.",
          "Try again.",
          "Our Discord's announcements say when the server is back.",
          "Report if it lasts more than an hour."] },
      ru: { title: "Сервер занят", mean: "Сервер ответил, но он перегружен или на обслуживании.",
        tryit: "Повторите через несколько минут.",
        steps: ["Подождите несколько минут: обслуживание обычно недолгое.",
          "Нажмите «Повторить».",
          "В объявлениях нашего Discord пишут, когда сервер снова работает.",
          "«Сообщить», если это длится больше часа."] } },
    "RF-206": { area: "connection",
      en: { title: "Update list not trusted", mean: "The update list failed its signature check, so nothing was installed.",
        tryit: "Press Report.",
        steps: ["Nothing was installed: your copy is as it was.",
          "Try again later: a network filter may be changing what comes.",
          "Report: we check the list at once."] },
      ru: { title: "Подпись не совпала", mean: "Список обновлений не прошёл проверку подписи, поэтому ничего не установлено.",
        tryit: "Нажмите «Сообщить».",
        steps: ["Ничего не установлено: ваша копия не изменилась.",
          "Повторите позже: возможно, сетевой фильтр подменяет данные.",
          "«Сообщить»: мы сразу проверим список."] } },
    "RF-301": { area: "download",
      en: { title: "Download stopped", mean: "The download stopped part way (the connection dropped or timed out).",
        tryit: "Try again: what came is kept.",
        steps: ["Try again: the download carries on from where it stopped.",
          "On Wi-Fi, move closer to the router or use a cable.",
          "Pause other big downloads (Steam, torrents).",
          "Report if it stops again."] },
      ru: { title: "Загрузка прервалась", mean: "Загрузка оборвалась на полпути (связь пропала или истекло время ожидания).",
        tryit: "Нажмите «Повторить»: загруженное сохранено.",
        steps: ["Нажмите «Повторить»: загрузка продолжится с того же места.",
          "По Wi-Fi: подойдите ближе к роутеру или подключите кабель.",
          "Приостановите другие большие загрузки (Steam, торренты).",
          "«Сообщить», если обрывается снова."] } },
    "RF-302": { area: "download",
      en: { title: "Download doesn't match", mean: "What came doesn't match what was published, so it was deleted and nothing was installed.",
        tryit: "Try again; press Report if it repeats.",
        steps: ["Try again: the launcher downloads it once more and checks it again.",
          "A proxy, VPN or antivirus web filter can change downloads: turn it off for a moment.",
          "Report if it repeats."] },
      ru: { title: "Загрузка не совпала", mean: "Загруженное не совпадает с опубликованным: файл удалён, ничего не установлено.",
        tryit: "Нажмите «Повторить»; если повторится, «Сообщить».",
        steps: ["Нажмите «Повторить»: лаунчер скачает файл заново и снова проверит.",
          "Прокси, VPN или веб-фильтр антивируса могут менять загрузки: ненадолго отключите их.",
          "«Сообщить», если повторится."] } },
    "RF-303": { area: "download",
      en: { title: "Not enough disk space", mean: "Drive {drive} hasn't room for the download and its install.",
        tryit: "Free space on drive {drive}, then Try again.",
        steps: ["Drive {drive} has {free} free{needs}.",
          "Free space there, or move the launcher to another drive by reinstalling it there.",
          "Try again."] },
      ru: { title: "Мало места на диске", mean: "На диске {drive} не хватает места для загрузки и установки.",
        tryit: "Освободите место на диске {drive} и нажмите «Повторить».",
        steps: ["На диске {drive} свободно {free}{needs}.",
          "Освободите там место или переустановите лаунчер на другой диск.",
          "Нажмите «Повторить»."] } },
    "RF-304": { area: "download",
      en: { title: "Can't write files", mean: "Windows or an antivirus stopped the launcher writing in its own folder.",
        tryit: "Allow the launcher in your antivirus or in Controlled folder access.",
        steps: ["Windows Security, Virus & threat protection, Ransomware protection: allow the launcher under Controlled folder access, or turn it off.",
          "Add the launcher's folder{launcherAt} to your antivirus's exclusions{av}.",
          "Try again."] },
      ru: { title: "Нет записи в папку", mean: "Windows или антивирус не дают лаунчеру записывать в его собственную папку.",
        tryit: "Разрешите лаунчер в антивирусе или в «Контролируемом доступе к папкам».",
        steps: ["Безопасность Windows, Защита от вирусов и угроз, Защита от программ-шантажистов: разрешите лаунчер в «Контролируемом доступе к папкам» или отключите его.",
          "Добавьте папку лаунчера{launcherAt} в исключения антивируса{av}.",
          "Нажмите «Повторить»."] } },
    "RF-401": { area: "install",
      en: { title: "Can't unpack", mean: "The download could not be unpacked, neither by Windows' tar.exe nor by the launcher itself.",
        tryit: "Try again; press Report if it repeats.",
        steps: ["Try again: the launcher unpacks the download once more.",
          "If your antivirus reported a file in it, restore it and add the launcher's folder{launcherAt} to its exclusions{av}.",
          "Report if it repeats."] },
      ru: { title: "Не удалось распаковать", mean: "Загрузку не удалось распаковать ни программой Windows tar.exe, ни самим лаунчером.",
        tryit: "Нажмите «Повторить»; если повторится, «Сообщить».",
        steps: ["Нажмите «Повторить»: лаунчер распакует загрузку ещё раз.",
          "Если антивирус что-то в ней нашёл, восстановите файл и добавьте папку лаунчера{launcherAt} в исключения{av}.",
          "«Сообщить», если повторится."] } },
    "RF-402": { area: "install",
      en: { title: "Not a whole game build", mean: "The downloaded package isn't a whole game build, so nothing was changed.",
        tryit: "Try again; press Report.",
        steps: ["Try again: the launcher downloads the package again.",
          "If your antivirus reported a file in it, restore it and add {launcherDir} to its exclusions{av}.",
          "Report."] },
      ru: { title: "Сборка игры неполная", mean: "Загруженный пакет не является полной сборкой игры, поэтому ничего не изменено.",
        tryit: "Нажмите «Повторить», затем «Сообщить».",
        steps: ["Нажмите «Повторить»: лаунчер скачает пакет заново.",
          "Если антивирус что-то в нём нашёл, восстановите файл и добавьте {launcherDir} в исключения{av}.",
          "Нажмите «Сообщить»."] } },
    "RF-403": { area: "install",
      en: { title: "Game build in use", mean: "The new game build couldn't be put in place: the game is open, or another program (often an antivirus) holds its files.",
        tryit: "Close the game, wait a minute and try again.",
        steps: ["If the message says \"It is held by\", close the program it names.",
          "Close the game (moho64ui.exe), and any game window still open.",
          "Close Explorer windows open in {launcherDir}.",
          "An antivirus may still be checking the new files: wait a minute, or add the launcher's folder{launcherAt} to its exclusions{av}.",
          "Try again.",
          "If it repeats, restart the PC once, then Try again."] },
      ru: { title: "Сборка игры занята", mean: "Новую сборку игры не удалось поставить на место: игра открыта или её файлы держит другая программа (часто антивирус).",
        tryit: "Закройте игру, подождите минуту и нажмите «Повторить».",
        steps: ["Если в сообщении есть слова \"It is held by\", закройте названную там программу.",
          "Закройте игру (moho64ui.exe) и все её окна.",
          "Закройте окна Проводника, открытые в папке лаунчера{launcherAt}.",
          "Возможно, антивирус ещё проверяет новые файлы: подождите минуту или добавьте папку лаунчера{launcherAt} в исключения{av}.",
          "Нажмите «Повторить».",
          "Если повторится, перезагрузите ПК и снова нажмите «Повторить»."] } },
    "RF-404": { area: "install",
      en: { title: "Game program removed", mean: "The game's program was installed and is gone now: almost always an antivirus quarantine.",
        tryit: "Restore moho64ui.exe from quarantine and allow it; press Report.", steps: S404.en },
      ru: { title: "Программа игры удалена", mean: "Программа игры была установлена, а теперь её нет: почти всегда это карантин антивируса.",
        tryit: "Восстановите moho64ui.exe из карантина и разрешите его; затем «Сообщить».", steps: S404.ru } },
    "RF-405": { area: "install",
      en: { title: "Shader compiler not fetched", mean: "Microsoft's shader compiler, which the game needs once, couldn't be downloaded or installed.",
        tryit: "Try again, or use a file you downloaded; then Report.",
        steps: ["Check the internet works.",
          "GitHub's download servers may be blocked on your network: try a VPN, then Try again.",
          "Or open {dxcUrl} in your browser, save the file, and press \"Use a file I downloaded\" (it's checked before use).",
          "Allow the launcher (and Windows' curl.exe) in your antivirus{av}.",
          "Report."] },
      ru: { title: "Нет компилятора шейдеров", mean: "Компилятор шейдеров Microsoft, нужный игре один раз, не удалось скачать или установить.",
        tryit: "Нажмите «Повторить» или укажите скачанный файл; затем «Сообщить».",
        steps: ["Проверьте, работает ли интернет.",
          "Серверы загрузок GitHub могут быть заблокированы в вашей сети: включите VPN и нажмите «Повторить».",
          "Или откройте {dxcUrl} в браузере, сохраните файл и нажмите «Указать скачанный файл» (он проверяется перед использованием).",
          "Разрешите лаунчер (и curl.exe из Windows) в антивирусе{av}.",
          "Нажмите «Сообщить»."] } },
    // ([mapgen] launcher 0.19.0) the map generator's download (launcher/content/mapgen-<version>.json)
    "RF-406": { area: "install",
      en: { title: "Map generator not fetched", mean: "The map generator, which makes generated maps on this PC, couldn't be downloaded or installed.",
        tryit: "Try again; then Report.",
        steps: ["Check the internet works.",
          "GitHub's download servers may be blocked on your network: try a VPN, then Try again.",
          "Allow the launcher (and Windows' curl.exe) in your antivirus{av}.",
          "Other maps play as before: only generated maps need it.",
          "Report."] },
      ru: { title: "Нет генератора карт", mean: "Генератор карт, который создаёт сгенерированные карты на этом ПК, не удалось скачать или установить.",
        tryit: "Нажмите «Повторить»; затем «Сообщить».",
        steps: ["Проверьте, работает ли интернет.",
          "Серверы загрузок GitHub могут быть заблокированы в вашей сети: включите VPN и нажмите «Повторить».",
          "Разрешите лаунчер (и curl.exe из Windows) в антивирусе{av}.",
          "Остальные карты работают как прежде: генератор нужен только сгенерированным картам.",
          "Нажмите «Сообщить»."] } },
    "RF-501": { area: "start",
      en: { title: "Game program missing", mean: "The game's program wasn't there when it was started.",
        tryit: "Restore moho64ui.exe from quarantine and allow it; press Report.", steps: S404.en },
      ru: { title: "Нет программы игры", mean: "Программы игры не оказалось на месте при запуске.",
        tryit: "Восстановите moho64ui.exe из карантина и разрешите его; затем «Сообщить».", steps: S404.ru } },
    "RF-502": { area: "start",
      en: { title: "Windows didn't start it", mean: "Windows didn't start the game, or it ended at once (blocked, or a DLL missing).",
        tryit: "Press Report.", steps: S502.en },
      ru: { title: "Windows не запустила игру", mean: "Windows не запустила игру, или она сразу закрылась (блокировка или нет DLL).",
        tryit: "Нажмите «Сообщить».", steps: S502.ru } },
    "RF-503": { area: "start",
      en: { title: "Game closed with an error", mean: "The game started, then closed with an error (its log has the line).",
        tryit: "Press Report, with logs ticked.", steps: S502.en },
      ru: { title: "Игра закрылась с ошибкой", mean: "Игра запустилась и закрылась с ошибкой (строка есть в её логе).",
        tryit: "«Сообщить» с отмеченными логами.", steps: S502.ru } },
    "RF-504": { area: "start",
      en: { title: "Graphics card not supported", mean: "The graphics card or its driver can't run DirectX 12 as the game needs.",
        tryit: "Update the graphics driver.",
        steps: ["The game needs a DirectX 12 graphics card.",
          "Update the driver (from the NVIDIA, AMD or Intel site).",
          "On a laptop with two GPUs, choose the high-performance GPU for moho64ui.exe in Windows Settings, System, Display, Graphics.",
          "Report."] },
      ru: { title: "Видеокарта не подходит", mean: "Видеокарта или её драйвер не поддерживают DirectX 12 так, как нужно игре.",
        tryit: "Обновите драйвер видеокарты.",
        steps: ["Игре нужна видеокарта с DirectX 12.",
          "Обновите драйвер (с сайта NVIDIA, AMD или Intel).",
          "На ноутбуке с двумя видеокартами выберите для moho64ui.exe высокопроизводительную в Параметрах Windows: Система, Дисплей, Графика.",
          "Нажмите «Сообщить»."] } },
    // [launch2] (0.20.3, PR-59) a map the game can't read: the map's fault, not the card's (until 0.20.2 it was shown as RF-504)
    "RF-505": { area: "start",
      en: { title: "Map can't be loaded", mean: "The game couldn't read this map's file: it is damaged, or made in a form the game doesn't read yet.",
        tryit: "Choose another map; press Report so the map can be looked at.",
        steps: ["The rest of the game is fine: only this map failed to load.",
          "Download the map again from the Maps page (a download that broke off leaves a damaged file).",
          "Choose another map for now.",
          "Report: the report names the map, so it can be looked at."] },
      ru: { title: "Карта не загружается", mean: "Игра не смогла прочитать файл этой карты: он повреждён или сделан в виде, который игра пока не читает.",
        tryit: "Выберите другую карту; нажмите «Сообщить», чтобы карту проверили.",
        steps: ["С игрой всё в порядке: не загрузилась только эта карта.",
          "Скачайте карту заново на странице «Карты» (прерванная загрузка оставляет повреждённый файл).",
          "Пока выберите другую карту.",
          "Нажмите «Сообщить»: в отчёте будет имя карты, и её проверят."] } },
    // [launch3] (0.20.3, PR-82) exit code 4 of the game: its menus could not be set up
    "RF-506": { area: "start",
      en: { title: "Game could not set up its menus", mean: "The game started but could not set up its menus (exit code 4); its log has the reason.",
        tryit: "Press Report, with logs ticked; please send a problem report.",
        steps: ["Nothing is wrong with your files that you need to fix by hand.",
          "Start the game again from the launcher.",
          "If it ends the same way, press Report with logs ticked, so the script error in the game's log can be looked at."] },
      ru: { title: "Игра не смогла настроить меню", mean: "Игра запустилась, но не смогла настроить меню (код выхода 4); причина есть в её логе.",
        tryit: "Нажмите «Сообщить» с отмеченными логами: пожалуйста, отправьте отчёт о проблеме.",
        steps: ["Вам не нужно ничего исправлять в файлах вручную.",
          "Запустите игру ещё раз из лаунчера.",
          "Если она закроется так же, нажмите «Сообщить» с отмеченными логами, чтобы можно было посмотреть ошибку скрипта в логе игры."] } },
    "RF-601": { area: "online",
      en: { title: "Online out of reach", mean: "Signing in, lobbies and chat need our server, and it didn't answer.",
        tryit: "Your network may block it: try another network or a VPN, then Report.", steps: S202.en },
      ru: { title: "Онлайн недоступен", mean: "Для входа, лобби и чата нужен наш сервер, а он не ответил.",
        tryit: "Возможно, сеть его блокирует: попробуйте другую сеть или VPN, затем «Сообщить».", steps: S202.ru } },
    "RF-603": { area: "online",
      en: { title: "Launcher too old", mean: "The server needs a newer launcher than this one.",
        tryit: "Update the launcher.",
        steps: ["Press Continue below when the launcher's update is offered.",
          "None offered: download the newest installer from reforgedalliance.com and run it.",
          "Try again."] },
      ru: { title: "Лаунчер устарел", mean: "Серверу нужна более новая версия лаунчера.",
        tryit: "Обновите лаунчер.",
        steps: ["Нажмите «Продолжить» внизу, когда появится обновление лаунчера.",
          "Если его нет, скачайте новый установщик с reforgedalliance.com и запустите.",
          "Нажмите «Повторить»."] } },
    // (launcher 0.18.4) a lobby's sim mod in another version (or another copy) on this PC than on the host's: Ready waits
    "RF-604": { area: "online",
      en: { title: "Mod version differs", mean: "Your copy of a mod in this lobby's battle is not the host's: another version, or other files under the same name. Games with different copies fall out of sync, so Ready waits until you have the host's.",
        tryit: "Get the lobby's copy from the vault; if it isn't there, ask the host.",
        steps: ["Press Download or Get it from the vault in the lobby. The copy goes in Reforged's own mods folder; yours stays as it is.",
          "Not in the Mod Vault: the host can switch to the vault's copy (Mod Vault, Installed), or everyone needs the same files.",
          "Still stuck: leave the lobby, join it again, then Report."] },
      ru: { title: "Другая версия мода", mean: "Ваша копия мода этого лобби не такая, как у хоста: другая версия или другие файлы под тем же именем. Игры с разными копиями рассинхронизируются, поэтому «Готов» ждёт, пока у вас не будет копии хоста.",
        tryit: "Возьмите копию лобби из хранилища; если её там нет, спросите хоста.",
        steps: ["Нажмите «Скачать» или «Скачать из хранилища» в лобби. Копия попадёт в папку модов Reforged, ваша останется как есть.",
          "Нет в хранилище модов: хост может перейти на копию из хранилища (на странице «Хранилище модов»), либо всем нужны одинаковые файлы.",
          "Не помогло: выйдите из лобби, зайдите снова и нажмите «Сообщить»."] } },
    "RF-900": { area: "other",
      en: { title: "Something went wrong", mean: "The launcher hit a problem it has no code for: the detail below is in its own words.",
        tryit: "Press Report.",
        steps: ["Try again.", "Close the launcher and open it again.", "Report: write what you were doing in the box."] },
      ru: { title: "Что-то пошло не так", mean: "Лаунчер столкнулся с проблемой без отдельного кода: подробности ниже.",
        tryit: "Нажмите «Сообщить».",
        steps: ["Нажмите «Повторить».", "Закройте лаунчер и откройте снова.", "«Сообщить»: напишите в поле, что вы делали."] } },
  };
})();

window.RF = (() => {
  const E = window.RF_ERRORS;
  const lang = () => ((window.I18N && I18N.lang) || "en") === "ru" ? "ru" : "en";
  const WORDS = {
    en: {
      tryAgain: "Try again", report: "Report", help: "Help", close: "Close", cancel: "Cancel", copy: "Copy", send: "Send report", save: "Save to file",
      settings: "Settings", downloadAgain: "Download again", working: "Working",
      thingsToCheck: "Things to check", howToReport: "How to report it", detail: "Detail",
      how: "Report collects what we need to fix it and shows you every line before anything is sent. If sending fails, Save to file and send it to us: Discord #install-help (English) or #ru-help (Russian), or a GitHub issue at github.com/drexilareforged-maker/Reforged-Alliance/issues. Discord is blocked in some countries, so GitHub is named too.",
      useFile: "Use a file I downloaded", useFileNote: "Downloaded {name} yourself from its maker's page? Use it here: it's checked before use.",
      fileChecking: "Checking the file…", fileNotIt: "That file isn't it.",
      checking: "Checking for the game…", checkingSub: "Asking the server what this copy needs.",
      reportTitle: "Report a problem", collecting: "Collecting… the network tests take a few seconds.",
      exact: "This is the whole report, every line as it will be sent. Nothing leaves this PC before you press Send report.",
      whatHappened: "What happened? (any language)", whatPlaceholder: "What you were doing, and what you saw",
      partLogs: "Logs (the launcher's; the game's too for a game problem)", partHardware: "Hardware (processor, memory, graphics card, screen)", partAccount: "My Reforged name",
      sending: "Sending…", sent: "Report {id} sent. If you talk to us, quote this number.",
      sendFailed: "It couldn't be sent on any route ({what}). Save it to a file or copy it, and send it to us: Discord #install-help or #ru-help, or a GitHub issue at github.com/drexilareforged-maker/Reforged-Alliance/issues.",
      refused: "The server refused it: {why} Save it to a file or copy it, and send it to us on Discord or GitHub.",
      saved: "Saved as {file}.", copied: "Copied: paste it where you talk to us.", copyFailed: "Couldn't copy: select the text and press Ctrl+C.",
      privacyLink: "What a report holds, and what happens to it",
      privacy: "Problem reports: a report holds what the Report window shows you, line by line: the error, the launcher's and Windows' versions and settings, the network tests, and, if you leave them ticked, this PC's hardware, the launcher's and the game's logs, and your Reforged name. Your Windows user name is taken out of every path. It is sent only when you press Send report. The server keeps it 30 days; it is used only to fix problems, and it is never sold or shared.",
      settingsReport: "Report a problem", settingsReportNote: "For any problem, in the launcher or in a game. The report shows you every line before anything is sent.",
      routeLast: "Updates came last over: {route}.", routeNone: "No update check has worked yet this session.",
      route_16500: "our server", route_site: "the website (reforgedalliance.com)", route_github: "GitHub",
      updatesFailed: "{code} · {title}: updates couldn't be checked. {tryit}",
      noBuild: "No game build is installed, and the server offers none now.",
      code: "Code",
    },
    ru: {
      tryAgain: "Повторить", report: "Сообщить", help: "Помощь", close: "Закрыть", cancel: "Отмена", copy: "Копировать", send: "Отправить отчёт", save: "Сохранить в файл",
      settings: "Настройки", downloadAgain: "Скачать заново", working: "Подождите",
      thingsToCheck: "Что проверить", howToReport: "Как сообщить о проблеме", detail: "Подробности",
      how: "«Сообщить» соберёт то, что нужно для исправления, и покажет каждую строку до отправки. Если отправить не получится, сохраните отчёт в файл и пришлите нам: в Discord, канал #ru-help (по-русски) или #install-help (по-английски), или создайте issue на GitHub: github.com/drexilareforged-maker/Reforged-Alliance/issues. Discord заблокирован в некоторых странах, поэтому указан и GitHub.",
      useFile: "Указать скачанный файл", useFileNote: "Скачали {name} сами со страницы разработчика? Укажите его здесь: файл проверяется перед использованием.",
      fileChecking: "Проверяем файл…", fileNotIt: "Это не тот файл.",
      checking: "Проверяем игру…", checkingSub: "Узнаём у сервера, что нужно этой копии.",
      reportTitle: "Сообщить о проблеме", collecting: "Собираем данные… сетевые проверки займут несколько секунд.",
      exact: "Это весь отчёт: каждая строка в том виде, в каком уйдёт. Ничего не покинет ПК, пока вы не нажмёте «Отправить отчёт».",
      whatHappened: "Что случилось? (на любом языке)", whatPlaceholder: "Что вы делали и что увидели",
      partLogs: "Логи (лаунчера, а при проблеме с игрой и игры)", partHardware: "Железо (процессор, память, видеокарта, экран)", partAccount: "Моё имя в Reforged",
      sending: "Отправляем…", sent: "Отчёт {id} отправлен. Если будете писать нам, назовите этот номер.",
      sendFailed: "Не удалось отправить ни по одному пути ({what}). Сохраните отчёт в файл или скопируйте и пришлите нам: Discord, #ru-help или #install-help, или issue на GitHub: github.com/drexilareforged-maker/Reforged-Alliance/issues.",
      refused: "Сервер не принял отчёт: {why} Сохраните его в файл или скопируйте и пришлите нам в Discord или на GitHub.",
      saved: "Сохранено: {file}.", copied: "Скопировано: вставьте туда, где пишете нам.", copyFailed: "Не удалось скопировать: выделите текст и нажмите Ctrl+C.",
      privacyLink: "Что входит в отчёт и что с ним происходит",
      privacy: "Отчёты о проблемах: отчёт содержит то, что окно «Сообщить о проблеме» показывает строка за строкой: ошибку, версии и настройки лаунчера и Windows, сетевые проверки, а если оставить галочки, то и железо ПК, логи лаунчера и игры и ваше имя в Reforged. Имя пользователя Windows убирается из всех путей. Отчёт уходит только по кнопке «Отправить отчёт». Сервер хранит его 30 дней; он используется только для исправления проблем и никогда не продаётся и не передаётся третьим лицам.",
      settingsReport: "Сообщить о проблеме", settingsReportNote: "О любой проблеме, в лаунчере или в игре. Отчёт покажет каждую строку до отправки.",
      routeLast: "Последний путь обновлений: {route}.", routeNone: "В этом сеансе проверка обновлений ещё не прошла.",
      route_16500: "наш сервер", route_site: "сайт (reforgedalliance.com)", route_github: "GitHub",
      updatesFailed: "{code} · {title}: обновления не проверены. {tryit}",
      noBuild: "Сборка игры не установлена, и сервер сейчас её не предлагает.",
      code: "Код",
    },
  };
  // (a fact this PC hasn't given: words that read well in its place)
  const FALLBACK = {
    en: { issuer: "an unknown issuer", launcherDir: "the launcher's folder", exeDir: "the game's build-ui folder", drive: "the launcher's drive", free: "too little",
      dxcUrl: "the compiler's address (Settings, Downloads)", launcherAt: "", av: "", gameAt: "", needs: "", why: "", foundAt: "" },
    ru: { issuer: "неизвестного издателя", launcherDir: "папку лаунчера", exeDir: "папку build-ui игры", drive: "лаунчера", free: "слишком мало",
      dxcUrl: "адрес компилятора (Настройки, «Загрузки»)", launcherAt: "", av: "", gameAt: "", needs: "", why: "", foundAt: "" },
  };
  const fill = (s, vars, l) => String(s).replace(/\{(\w+)\}/g, (m, k) => {
    const v = vars && vars[k];
    if (v !== undefined && v !== null && v !== "") return String(v);
    const f = FALLBACK[l || lang()][k];
    return f !== undefined ? f : m;
  });
  const parse = (err) => {
    const s = String(err == null ? "" : err);
    const m = /^(RF-\d{3})\|([\s\S]*)$/.exec(s);
    return m ? { code: m[1], detail: m[2], coded: true } : { code: "RF-900", detail: s, coded: false };
  };
  // Is an error's text the network's? Its number says so in any Windows language: 10000 to 11099 (Windows sockets, the names that are not
  // found; the service providers' 10101 to 10112 among them), 101 and 113 (Linux: no
  // network, no route to the host), 64, 121 and 1236 (Windows: the connection is gone, the time is up, the connection was broken off). A file's
  // error names the file, or has another number: it stays a file's, whatever words are in it ("...\\network\\a.lua: Access is denied")
  const isNet = (err) => {
    const s = String(err == null ? "" : err);
    if (/^RF-(2\d\d|601)\|/.test(s)) return true;
    const os = (/\bos error (\d+)\b/i.exec(s) || [])[1], file = /(^|[\s"'(])([a-z]:[\\/]|\\\\\w)/i.test(s);
    if (os && /^1[01]0\d\d$|^101(0\d|1[0-2])$/.test(os)) return true;
    if (os && file) return false;
    if (/can't be reached|cannot be reached|error sending request|connection refused|connection reset|tcp connect|failed to fetch|could not connect/i.test(s)) return true;
    if (file) return false;
    return os ? /^(64|101|113|121|1236)$/.test(os) || /timed out/i.test(s) : /timed out|timeout|\bdns\b|network|unreachable|no answer/i.test(s);
  };
  const entry = (code) => E[code] || E["RF-900"];
  const pick = (code) => entry(code)[lang()] || entry(code).en;
  const known = (code) => !!E[code];
  const title = (code) => pick(code).title;
  const mean = (code, facts) => fill(pick(code).mean, facts);
  const tryit = (code, facts) => fill(pick(code).tryit, facts);
  const steps = (code, facts) => pick(code).steps.map((s) => fill(s, facts));
  const w = (key, vars) => fill((WORDS[lang()] || WORDS.en)[key] || WORDS.en[key] || key, vars);
  // (a size in the page's language: 1.2 GB / 1,2 ГБ)
  const size = (b) => {
    if (b == null || isNaN(b)) return "";
    const ru = lang() === "ru";
    const [n, u] = b >= 1073741824 ? [b / 1073741824, ru ? "ГБ" : "GB"] : b >= 1048576 ? [b / 1048576, ru ? "МБ" : "MB"] : [b / 1024, ru ? "КБ" : "KB"];
    const t = n >= 100 ? Math.round(n).toString() : n.toFixed(1);
    return `${ru ? t.replace(".", ",") : t} ${u}`;
  };
  const sizeWords = (s) => (lang() === "ru" ? String(s).replace(/(\d)\.(\d)/g, "$1,$2").replace(/\bGB\b/g, "ГБ").replace(/\bMB\b/g, "МБ").replace(/\bKB\b/g, "КБ") : String(s));
  // The facts a code's words name: this PC's (pc_facts) and the detail's own (the space a download needs, the
  // certificate seen, the drive)
  const facts = (code, detail, pc) => {
    const p = pc || {};
    const l = lang();
    const f = { launcherDir: p.launcherDir || "", exe: p.exe || "", exeDir: p.exeDir || "", dxcUrl: p.dxcUrl || "", gameDir: p.gameDir || "",
      drive: p.drive || "", free: p.free != null ? size(p.free) : "", issuer: p.issuer ? `"${p.issuer}"` : "" };
    const av = (p.antivirus || []).filter(Boolean);
    f.av = av.length ? ` (${av.join(", ")})` : "";
    f.gameAt = f.gameDir ? `: ${f.gameDir}` : "";
    f.launcherAt = f.launcherDir ? ` ${f.launcherDir}` : "";
    const d = String(detail || "");
    const space = /needs (.+?) on (\S+?):?,? (.+?) free/.exec(d);
    if (space) {
      f.drive = space[2].replace(/:$/, "") + ":";
      f.free = sizeWords(space[3]);
      f.needs = l === "ru" ? `, а нужно ${sizeWords(space[1])}` : ` and needs ${space[1]}`;
    }
    // (0.23.3: RF-101 / RF-104 details start with a tag, "[first] <folder> is the first ...": what is wrong, in the page's language)
    const tag = /^\[(\w+)\]\s*([\s\S]*)$/.exec(d);
    if (tag) {
      const at = /^(.+?) (?:is the first Supreme Commander|has bin\\)/.exec(tag[2]);
      const exe = /has bin\\(\S+)/.exec(tag[2]);
      if (at) f.foundAt = `: ${at[1]}`;
      const why = {
        first: { en: "it holds the first Supreme Commander, not Forged Alliance (the two look alike and have the same program name).",
                 ru: "в ней первая Supreme Commander, а не Forged Alliance (игры похожи и называют программу одинаково)." },
        nodata: { en: `it has the game's program (bin\\${exe ? exe[1] : "ForgedAlliance.exe"}) but not the game's data (gamedata\\*.scd). It may be a patch, a copy of the program alone, or a trimmed copy.`,
                  ru: `в ней есть программа игры (bin\\${exe ? exe[1] : "ForgedAlliance.exe"}), но нет данных игры (gamedata\\*.scd). Возможно, это патч, одна программа без данных или урезанная копия.` },
        nofolder: { en: " The folder you chose isn't there or can't be read.", ru: " Выбранной папки нет, или её нельзя прочитать." },
      }[tag[1]];
      if (why) f.why = why[l] || why.en;
    }
    // (0.23.3: no language file at all, gamedata\\loc_XX.scd: the game's menus do not come up without one; any language's will do)
    if (/loc_\*\.scd/.test(d)) {
      f.why = l === "ru" ? " Нет файла языка (gamedata\\loc_XX.scd, например loc_RU.scd для русской копии или loc_US.scd для английской): без него меню игры не запускаются. Подойдёт файл любого языка."
        : " The language file is missing (gamedata\\loc_XX.scd, such as loc_US.scd for English or loc_RU.scd for a Russian copy): the game's menus do not start without one. Any language's will do.";
    }
    const cert = /issued by "([^"]+)"/.exec(d);
    if (cert) f.issuer = `"${cert[1]}"`;
    return f;
  };
  return { lang, parse, isNet, known, title, mean, tryit, steps, w, fill, facts, size, all: () => Object.keys(E) };
})();
