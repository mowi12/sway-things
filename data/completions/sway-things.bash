_sway__things() {
    local i cur prev opts cmd
    COMPREPLY=()
    if [[ "${BASH_VERSINFO[0]}" -ge 4 ]]; then
        cur="$2"
    else
        cur="${COMP_WORDS[COMP_CWORD]}"
    fi
    prev="$3"
    cmd=""
    opts=""

    for i in "${COMP_WORDS[@]:0:COMP_CWORD}"
    do
        case "${cmd},${i}" in
            ",$1")
                cmd="sway__things"
                ;;
            sway__things,brightness)
                cmd="sway__things__subcmd__brightness"
                ;;
            sway__things,clipboard)
                cmd="sway__things__subcmd__clipboard"
                ;;
            sway__things,doctor)
                cmd="sway__things__subcmd__doctor"
                ;;
            sway__things,export)
                cmd="sway__things__subcmd__export"
                ;;
            sway__things,get)
                cmd="sway__things__subcmd__get"
                ;;
            sway__things,help)
                cmd="sway__things__subcmd__help"
                ;;
            sway__things,history)
                cmd="sway__things__subcmd__history"
                ;;
            sway__things,hook)
                cmd="sway__things__subcmd__hook"
                ;;
            sway__things,import)
                cmd="sway__things__subcmd__import"
                ;;
            sway__things,night-light)
                cmd="sway__things__subcmd__night__subcmd__light"
                ;;
            sway__things,notifications)
                cmd="sway__things__subcmd__notifications"
                ;;
            sway__things,open)
                cmd="sway__things__subcmd__open"
                ;;
            sway__things,power-profile)
                cmd="sway__things__subcmd__power__subcmd__profile"
                ;;
            sway__things,record)
                cmd="sway__things__subcmd__record"
                ;;
            sway__things,reset)
                cmd="sway__things__subcmd__reset"
                ;;
            sway__things,screenshot)
                cmd="sway__things__subcmd__screenshot"
                ;;
            sway__things,set)
                cmd="sway__things__subcmd__set"
                ;;
            sway__things,show-generated)
                cmd="sway__things__subcmd__show__subcmd__generated"
                ;;
            sway__things,wallpaper)
                cmd="sway__things__subcmd__wallpaper"
                ;;
            sway__things__subcmd__brightness,down)
                cmd="sway__things__subcmd__brightness__subcmd__down"
                ;;
            sway__things__subcmd__brightness,get)
                cmd="sway__things__subcmd__brightness__subcmd__get"
                ;;
            sway__things__subcmd__brightness,help)
                cmd="sway__things__subcmd__brightness__subcmd__help"
                ;;
            sway__things__subcmd__brightness,set)
                cmd="sway__things__subcmd__brightness__subcmd__set"
                ;;
            sway__things__subcmd__brightness,up)
                cmd="sway__things__subcmd__brightness__subcmd__up"
                ;;
            sway__things__subcmd__brightness__subcmd__help,down)
                cmd="sway__things__subcmd__brightness__subcmd__help__subcmd__down"
                ;;
            sway__things__subcmd__brightness__subcmd__help,get)
                cmd="sway__things__subcmd__brightness__subcmd__help__subcmd__get"
                ;;
            sway__things__subcmd__brightness__subcmd__help,help)
                cmd="sway__things__subcmd__brightness__subcmd__help__subcmd__help"
                ;;
            sway__things__subcmd__brightness__subcmd__help,set)
                cmd="sway__things__subcmd__brightness__subcmd__help__subcmd__set"
                ;;
            sway__things__subcmd__brightness__subcmd__help,up)
                cmd="sway__things__subcmd__brightness__subcmd__help__subcmd__up"
                ;;
            sway__things__subcmd__clipboard,clear)
                cmd="sway__things__subcmd__clipboard__subcmd__clear"
                ;;
            sway__things__subcmd__clipboard,help)
                cmd="sway__things__subcmd__clipboard__subcmd__help"
                ;;
            sway__things__subcmd__clipboard,pick)
                cmd="sway__things__subcmd__clipboard__subcmd__pick"
                ;;
            sway__things__subcmd__clipboard__subcmd__help,clear)
                cmd="sway__things__subcmd__clipboard__subcmd__help__subcmd__clear"
                ;;
            sway__things__subcmd__clipboard__subcmd__help,help)
                cmd="sway__things__subcmd__clipboard__subcmd__help__subcmd__help"
                ;;
            sway__things__subcmd__clipboard__subcmd__help,pick)
                cmd="sway__things__subcmd__clipboard__subcmd__help__subcmd__pick"
                ;;
            sway__things__subcmd__help,brightness)
                cmd="sway__things__subcmd__help__subcmd__brightness"
                ;;
            sway__things__subcmd__help,clipboard)
                cmd="sway__things__subcmd__help__subcmd__clipboard"
                ;;
            sway__things__subcmd__help,doctor)
                cmd="sway__things__subcmd__help__subcmd__doctor"
                ;;
            sway__things__subcmd__help,export)
                cmd="sway__things__subcmd__help__subcmd__export"
                ;;
            sway__things__subcmd__help,get)
                cmd="sway__things__subcmd__help__subcmd__get"
                ;;
            sway__things__subcmd__help,help)
                cmd="sway__things__subcmd__help__subcmd__help"
                ;;
            sway__things__subcmd__help,history)
                cmd="sway__things__subcmd__help__subcmd__history"
                ;;
            sway__things__subcmd__help,hook)
                cmd="sway__things__subcmd__help__subcmd__hook"
                ;;
            sway__things__subcmd__help,import)
                cmd="sway__things__subcmd__help__subcmd__import"
                ;;
            sway__things__subcmd__help,night-light)
                cmd="sway__things__subcmd__help__subcmd__night__subcmd__light"
                ;;
            sway__things__subcmd__help,notifications)
                cmd="sway__things__subcmd__help__subcmd__notifications"
                ;;
            sway__things__subcmd__help,open)
                cmd="sway__things__subcmd__help__subcmd__open"
                ;;
            sway__things__subcmd__help,power-profile)
                cmd="sway__things__subcmd__help__subcmd__power__subcmd__profile"
                ;;
            sway__things__subcmd__help,record)
                cmd="sway__things__subcmd__help__subcmd__record"
                ;;
            sway__things__subcmd__help,reset)
                cmd="sway__things__subcmd__help__subcmd__reset"
                ;;
            sway__things__subcmd__help,screenshot)
                cmd="sway__things__subcmd__help__subcmd__screenshot"
                ;;
            sway__things__subcmd__help,set)
                cmd="sway__things__subcmd__help__subcmd__set"
                ;;
            sway__things__subcmd__help,show-generated)
                cmd="sway__things__subcmd__help__subcmd__show__subcmd__generated"
                ;;
            sway__things__subcmd__help,wallpaper)
                cmd="sway__things__subcmd__help__subcmd__wallpaper"
                ;;
            sway__things__subcmd__help__subcmd__brightness,down)
                cmd="sway__things__subcmd__help__subcmd__brightness__subcmd__down"
                ;;
            sway__things__subcmd__help__subcmd__brightness,get)
                cmd="sway__things__subcmd__help__subcmd__brightness__subcmd__get"
                ;;
            sway__things__subcmd__help__subcmd__brightness,set)
                cmd="sway__things__subcmd__help__subcmd__brightness__subcmd__set"
                ;;
            sway__things__subcmd__help__subcmd__brightness,up)
                cmd="sway__things__subcmd__help__subcmd__brightness__subcmd__up"
                ;;
            sway__things__subcmd__help__subcmd__clipboard,clear)
                cmd="sway__things__subcmd__help__subcmd__clipboard__subcmd__clear"
                ;;
            sway__things__subcmd__help__subcmd__clipboard,pick)
                cmd="sway__things__subcmd__help__subcmd__clipboard__subcmd__pick"
                ;;
            sway__things__subcmd__help__subcmd__history,restore)
                cmd="sway__things__subcmd__help__subcmd__history__subcmd__restore"
                ;;
            sway__things__subcmd__help__subcmd__hook,autostart)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__autostart"
                ;;
            sway__things__subcmd__help__subcmd__hook,clipboard)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__clipboard"
                ;;
            sway__things__subcmd__help__subcmd__hook,displays)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__displays"
                ;;
            sway__things__subcmd__help__subcmd__hook,gsettings)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__gsettings"
                ;;
            sway__things__subcmd__help__subcmd__hook,idle)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__idle"
                ;;
            sway__things__subcmd__help__subcmd__hook,launch)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__launch"
                ;;
            sway__things__subcmd__help__subcmd__hook,lid)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__lid"
                ;;
            sway__things__subcmd__help__subcmd__hook,mirror)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__mirror"
                ;;
            sway__things__subcmd__help__subcmd__hook,new-display)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__new__subcmd__display"
                ;;
            sway__things__subcmd__help__subcmd__hook,night-light)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__night__subcmd__light"
                ;;
            sway__things__subcmd__help__subcmd__hook,notification-click)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__notification__subcmd__click"
                ;;
            sway__things__subcmd__help__subcmd__hook,notification-daemon)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__notification__subcmd__daemon"
                ;;
            sway__things__subcmd__help__subcmd__hook,panel)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__panel"
                ;;
            sway__things__subcmd__help__subcmd__hook,quick)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__quick"
                ;;
            sway__things__subcmd__help__subcmd__hook,style)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__style"
                ;;
            sway__things__subcmd__help__subcmd__hook,timezone)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__timezone"
                ;;
            sway__things__subcmd__help__subcmd__hook,wallpaper)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__wallpaper"
                ;;
            sway__things__subcmd__help__subcmd__hook,waybar)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__waybar"
                ;;
            sway__things__subcmd__help__subcmd__hook,workspaces)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__workspaces"
                ;;
            sway__things__subcmd__help__subcmd__hook__subcmd__idle,lock)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__idle__subcmd__lock"
                ;;
            sway__things__subcmd__help__subcmd__hook__subcmd__idle,screens-off)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__idle__subcmd__screens__subcmd__off"
                ;;
            sway__things__subcmd__help__subcmd__hook__subcmd__idle,screens-on)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__idle__subcmd__screens__subcmd__on"
                ;;
            sway__things__subcmd__help__subcmd__hook__subcmd__idle,suspend)
                cmd="sway__things__subcmd__help__subcmd__hook__subcmd__idle__subcmd__suspend"
                ;;
            sway__things__subcmd__help__subcmd__notifications,dnd)
                cmd="sway__things__subcmd__help__subcmd__notifications__subcmd__dnd"
                ;;
            sway__things__subcmd__help__subcmd__notifications,import-swaync)
                cmd="sway__things__subcmd__help__subcmd__notifications__subcmd__import__subcmd__swaync"
                ;;
            sway__things__subcmd__help__subcmd__notifications,status)
                cmd="sway__things__subcmd__help__subcmd__notifications__subcmd__status"
                ;;
            sway__things__subcmd__help__subcmd__notifications,test)
                cmd="sway__things__subcmd__help__subcmd__notifications__subcmd__test"
                ;;
            sway__things__subcmd__help__subcmd__power__subcmd__profile,get)
                cmd="sway__things__subcmd__help__subcmd__power__subcmd__profile__subcmd__get"
                ;;
            sway__things__subcmd__help__subcmd__power__subcmd__profile,set)
                cmd="sway__things__subcmd__help__subcmd__power__subcmd__profile__subcmd__set"
                ;;
            sway__things__subcmd__help__subcmd__wallpaper,download)
                cmd="sway__things__subcmd__help__subcmd__wallpaper__subcmd__download"
                ;;
            sway__things__subcmd__help__subcmd__wallpaper,next)
                cmd="sway__things__subcmd__help__subcmd__wallpaper__subcmd__next"
                ;;
            sway__things__subcmd__history,help)
                cmd="sway__things__subcmd__history__subcmd__help"
                ;;
            sway__things__subcmd__history,restore)
                cmd="sway__things__subcmd__history__subcmd__restore"
                ;;
            sway__things__subcmd__history__subcmd__help,help)
                cmd="sway__things__subcmd__history__subcmd__help__subcmd__help"
                ;;
            sway__things__subcmd__history__subcmd__help,restore)
                cmd="sway__things__subcmd__history__subcmd__help__subcmd__restore"
                ;;
            sway__things__subcmd__hook,autostart)
                cmd="sway__things__subcmd__hook__subcmd__autostart"
                ;;
            sway__things__subcmd__hook,clipboard)
                cmd="sway__things__subcmd__hook__subcmd__clipboard"
                ;;
            sway__things__subcmd__hook,displays)
                cmd="sway__things__subcmd__hook__subcmd__displays"
                ;;
            sway__things__subcmd__hook,gsettings)
                cmd="sway__things__subcmd__hook__subcmd__gsettings"
                ;;
            sway__things__subcmd__hook,help)
                cmd="sway__things__subcmd__hook__subcmd__help"
                ;;
            sway__things__subcmd__hook,idle)
                cmd="sway__things__subcmd__hook__subcmd__idle"
                ;;
            sway__things__subcmd__hook,launch)
                cmd="sway__things__subcmd__hook__subcmd__launch"
                ;;
            sway__things__subcmd__hook,lid)
                cmd="sway__things__subcmd__hook__subcmd__lid"
                ;;
            sway__things__subcmd__hook,mirror)
                cmd="sway__things__subcmd__hook__subcmd__mirror"
                ;;
            sway__things__subcmd__hook,new-display)
                cmd="sway__things__subcmd__hook__subcmd__new__subcmd__display"
                ;;
            sway__things__subcmd__hook,night-light)
                cmd="sway__things__subcmd__hook__subcmd__night__subcmd__light"
                ;;
            sway__things__subcmd__hook,notification-click)
                cmd="sway__things__subcmd__hook__subcmd__notification__subcmd__click"
                ;;
            sway__things__subcmd__hook,notification-daemon)
                cmd="sway__things__subcmd__hook__subcmd__notification__subcmd__daemon"
                ;;
            sway__things__subcmd__hook,panel)
                cmd="sway__things__subcmd__hook__subcmd__panel"
                ;;
            sway__things__subcmd__hook,quick)
                cmd="sway__things__subcmd__hook__subcmd__quick"
                ;;
            sway__things__subcmd__hook,style)
                cmd="sway__things__subcmd__hook__subcmd__style"
                ;;
            sway__things__subcmd__hook,timezone)
                cmd="sway__things__subcmd__hook__subcmd__timezone"
                ;;
            sway__things__subcmd__hook,wallpaper)
                cmd="sway__things__subcmd__hook__subcmd__wallpaper"
                ;;
            sway__things__subcmd__hook,waybar)
                cmd="sway__things__subcmd__hook__subcmd__waybar"
                ;;
            sway__things__subcmd__hook,workspaces)
                cmd="sway__things__subcmd__hook__subcmd__workspaces"
                ;;
            sway__things__subcmd__hook__subcmd__help,autostart)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__autostart"
                ;;
            sway__things__subcmd__hook__subcmd__help,clipboard)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__clipboard"
                ;;
            sway__things__subcmd__hook__subcmd__help,displays)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__displays"
                ;;
            sway__things__subcmd__hook__subcmd__help,gsettings)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__gsettings"
                ;;
            sway__things__subcmd__hook__subcmd__help,help)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__help"
                ;;
            sway__things__subcmd__hook__subcmd__help,idle)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__idle"
                ;;
            sway__things__subcmd__hook__subcmd__help,launch)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__launch"
                ;;
            sway__things__subcmd__hook__subcmd__help,lid)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__lid"
                ;;
            sway__things__subcmd__hook__subcmd__help,mirror)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__mirror"
                ;;
            sway__things__subcmd__hook__subcmd__help,new-display)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__new__subcmd__display"
                ;;
            sway__things__subcmd__hook__subcmd__help,night-light)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__night__subcmd__light"
                ;;
            sway__things__subcmd__hook__subcmd__help,notification-click)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__notification__subcmd__click"
                ;;
            sway__things__subcmd__hook__subcmd__help,notification-daemon)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__notification__subcmd__daemon"
                ;;
            sway__things__subcmd__hook__subcmd__help,panel)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__panel"
                ;;
            sway__things__subcmd__hook__subcmd__help,quick)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__quick"
                ;;
            sway__things__subcmd__hook__subcmd__help,style)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__style"
                ;;
            sway__things__subcmd__hook__subcmd__help,timezone)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__timezone"
                ;;
            sway__things__subcmd__hook__subcmd__help,wallpaper)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__wallpaper"
                ;;
            sway__things__subcmd__hook__subcmd__help,waybar)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__waybar"
                ;;
            sway__things__subcmd__hook__subcmd__help,workspaces)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__workspaces"
                ;;
            sway__things__subcmd__hook__subcmd__help__subcmd__idle,lock)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__idle__subcmd__lock"
                ;;
            sway__things__subcmd__hook__subcmd__help__subcmd__idle,screens-off)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__idle__subcmd__screens__subcmd__off"
                ;;
            sway__things__subcmd__hook__subcmd__help__subcmd__idle,screens-on)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__idle__subcmd__screens__subcmd__on"
                ;;
            sway__things__subcmd__hook__subcmd__help__subcmd__idle,suspend)
                cmd="sway__things__subcmd__hook__subcmd__help__subcmd__idle__subcmd__suspend"
                ;;
            sway__things__subcmd__hook__subcmd__idle,help)
                cmd="sway__things__subcmd__hook__subcmd__idle__subcmd__help"
                ;;
            sway__things__subcmd__hook__subcmd__idle,lock)
                cmd="sway__things__subcmd__hook__subcmd__idle__subcmd__lock"
                ;;
            sway__things__subcmd__hook__subcmd__idle,screens-off)
                cmd="sway__things__subcmd__hook__subcmd__idle__subcmd__screens__subcmd__off"
                ;;
            sway__things__subcmd__hook__subcmd__idle,screens-on)
                cmd="sway__things__subcmd__hook__subcmd__idle__subcmd__screens__subcmd__on"
                ;;
            sway__things__subcmd__hook__subcmd__idle,suspend)
                cmd="sway__things__subcmd__hook__subcmd__idle__subcmd__suspend"
                ;;
            sway__things__subcmd__hook__subcmd__idle__subcmd__help,help)
                cmd="sway__things__subcmd__hook__subcmd__idle__subcmd__help__subcmd__help"
                ;;
            sway__things__subcmd__hook__subcmd__idle__subcmd__help,lock)
                cmd="sway__things__subcmd__hook__subcmd__idle__subcmd__help__subcmd__lock"
                ;;
            sway__things__subcmd__hook__subcmd__idle__subcmd__help,screens-off)
                cmd="sway__things__subcmd__hook__subcmd__idle__subcmd__help__subcmd__screens__subcmd__off"
                ;;
            sway__things__subcmd__hook__subcmd__idle__subcmd__help,screens-on)
                cmd="sway__things__subcmd__hook__subcmd__idle__subcmd__help__subcmd__screens__subcmd__on"
                ;;
            sway__things__subcmd__hook__subcmd__idle__subcmd__help,suspend)
                cmd="sway__things__subcmd__hook__subcmd__idle__subcmd__help__subcmd__suspend"
                ;;
            sway__things__subcmd__notifications,dnd)
                cmd="sway__things__subcmd__notifications__subcmd__dnd"
                ;;
            sway__things__subcmd__notifications,help)
                cmd="sway__things__subcmd__notifications__subcmd__help"
                ;;
            sway__things__subcmd__notifications,import-swaync)
                cmd="sway__things__subcmd__notifications__subcmd__import__subcmd__swaync"
                ;;
            sway__things__subcmd__notifications,status)
                cmd="sway__things__subcmd__notifications__subcmd__status"
                ;;
            sway__things__subcmd__notifications,test)
                cmd="sway__things__subcmd__notifications__subcmd__test"
                ;;
            sway__things__subcmd__notifications__subcmd__help,dnd)
                cmd="sway__things__subcmd__notifications__subcmd__help__subcmd__dnd"
                ;;
            sway__things__subcmd__notifications__subcmd__help,help)
                cmd="sway__things__subcmd__notifications__subcmd__help__subcmd__help"
                ;;
            sway__things__subcmd__notifications__subcmd__help,import-swaync)
                cmd="sway__things__subcmd__notifications__subcmd__help__subcmd__import__subcmd__swaync"
                ;;
            sway__things__subcmd__notifications__subcmd__help,status)
                cmd="sway__things__subcmd__notifications__subcmd__help__subcmd__status"
                ;;
            sway__things__subcmd__notifications__subcmd__help,test)
                cmd="sway__things__subcmd__notifications__subcmd__help__subcmd__test"
                ;;
            sway__things__subcmd__power__subcmd__profile,get)
                cmd="sway__things__subcmd__power__subcmd__profile__subcmd__get"
                ;;
            sway__things__subcmd__power__subcmd__profile,help)
                cmd="sway__things__subcmd__power__subcmd__profile__subcmd__help"
                ;;
            sway__things__subcmd__power__subcmd__profile,set)
                cmd="sway__things__subcmd__power__subcmd__profile__subcmd__set"
                ;;
            sway__things__subcmd__power__subcmd__profile__subcmd__help,get)
                cmd="sway__things__subcmd__power__subcmd__profile__subcmd__help__subcmd__get"
                ;;
            sway__things__subcmd__power__subcmd__profile__subcmd__help,help)
                cmd="sway__things__subcmd__power__subcmd__profile__subcmd__help__subcmd__help"
                ;;
            sway__things__subcmd__power__subcmd__profile__subcmd__help,set)
                cmd="sway__things__subcmd__power__subcmd__profile__subcmd__help__subcmd__set"
                ;;
            sway__things__subcmd__wallpaper,download)
                cmd="sway__things__subcmd__wallpaper__subcmd__download"
                ;;
            sway__things__subcmd__wallpaper,help)
                cmd="sway__things__subcmd__wallpaper__subcmd__help"
                ;;
            sway__things__subcmd__wallpaper,next)
                cmd="sway__things__subcmd__wallpaper__subcmd__next"
                ;;
            sway__things__subcmd__wallpaper__subcmd__help,download)
                cmd="sway__things__subcmd__wallpaper__subcmd__help__subcmd__download"
                ;;
            sway__things__subcmd__wallpaper__subcmd__help,help)
                cmd="sway__things__subcmd__wallpaper__subcmd__help__subcmd__help"
                ;;
            sway__things__subcmd__wallpaper__subcmd__help,next)
                cmd="sway__things__subcmd__wallpaper__subcmd__help__subcmd__next"
                ;;
            *)
                ;;
        esac
    done

    case "${cmd}" in
        sway__things)
            opts="-b -h -V --color --help --version get set reset show-generated history export import doctor open notifications hook screenshot record clipboard wallpaper brightness power-profile night-light help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 1 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                -b)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__brightness)
            opts="-h --device --color --help get set up down help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --device)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__brightness__subcmd__down)
            opts="-h --device --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --device)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__brightness__subcmd__get)
            opts="-h --device --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --device)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__brightness__subcmd__help)
            opts="get set up down help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__brightness__subcmd__help__subcmd__down)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__brightness__subcmd__help__subcmd__get)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__brightness__subcmd__help__subcmd__help)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__brightness__subcmd__help__subcmd__set)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__brightness__subcmd__help__subcmd__up)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__brightness__subcmd__set)
            opts="-h --device --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --device)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__brightness__subcmd__up)
            opts="-h --device --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --device)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__clipboard)
            opts="-h --color --help pick clear help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__clipboard__subcmd__clear)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__clipboard__subcmd__help)
            opts="pick clear help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__clipboard__subcmd__help__subcmd__clear)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__clipboard__subcmd__help__subcmd__help)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__clipboard__subcmd__help__subcmd__pick)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__clipboard__subcmd__pick)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__doctor)
            opts="-h --fix --overwrite --json --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__export)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__get)
            opts="-h --device --collection --workspace --app --json --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --device)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --collection)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --workspace)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --app)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help)
            opts="get set reset show-generated history export import doctor open notifications hook screenshot record clipboard wallpaper brightness power-profile night-light help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__brightness)
            opts="get set up down"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__brightness__subcmd__down)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__brightness__subcmd__get)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__brightness__subcmd__set)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__brightness__subcmd__up)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__clipboard)
            opts="pick clear"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__clipboard__subcmd__clear)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__clipboard__subcmd__pick)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__doctor)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__export)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__get)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__help)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__history)
            opts="restore"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__history__subcmd__restore)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook)
            opts="gsettings displays workspaces mirror new-display lid wallpaper clipboard night-light style idle launch autostart notification-click notification-daemon panel timezone quick waybar"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__autostart)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__clipboard)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__displays)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__gsettings)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__idle)
            opts="lock screens-off screens-on suspend"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__idle__subcmd__lock)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__idle__subcmd__screens__subcmd__off)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__idle__subcmd__screens__subcmd__on)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__idle__subcmd__suspend)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__launch)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__lid)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__mirror)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__new__subcmd__display)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__night__subcmd__light)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__notification__subcmd__click)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__notification__subcmd__daemon)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__panel)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__quick)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__style)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__timezone)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__wallpaper)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__waybar)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__hook__subcmd__workspaces)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__import)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__night__subcmd__light)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__notifications)
            opts="dnd status test import-swaync"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__notifications__subcmd__dnd)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__notifications__subcmd__import__subcmd__swaync)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__notifications__subcmd__status)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__notifications__subcmd__test)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__open)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__power__subcmd__profile)
            opts="get set"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__power__subcmd__profile__subcmd__get)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__power__subcmd__profile__subcmd__set)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__record)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__reset)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__screenshot)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__set)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__show__subcmd__generated)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__wallpaper)
            opts="next download"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__wallpaper__subcmd__download)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__help__subcmd__wallpaper__subcmd__next)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__history)
            opts="-h --json --color --help restore help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__history__subcmd__help)
            opts="restore help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__history__subcmd__help__subcmd__help)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__history__subcmd__help__subcmd__restore)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__history__subcmd__restore)
            opts="-h --yes --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook)
            opts="-h --color --help gsettings displays workspaces mirror new-display lid wallpaper clipboard night-light style idle launch autostart notification-click notification-daemon panel timezone quick waybar help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__autostart)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__clipboard)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__displays)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__gsettings)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help)
            opts="gsettings displays workspaces mirror new-display lid wallpaper clipboard night-light style idle launch autostart notification-click notification-daemon panel timezone quick waybar help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__autostart)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__clipboard)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__displays)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__gsettings)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__help)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__idle)
            opts="lock screens-off screens-on suspend"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__idle__subcmd__lock)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__idle__subcmd__screens__subcmd__off)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__idle__subcmd__screens__subcmd__on)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__idle__subcmd__suspend)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__launch)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__lid)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__mirror)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__new__subcmd__display)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__night__subcmd__light)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__notification__subcmd__click)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__notification__subcmd__daemon)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__panel)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__quick)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__style)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__timezone)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__wallpaper)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__waybar)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__help__subcmd__workspaces)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__idle)
            opts="-h --color --help lock screens-off screens-on suspend help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__idle__subcmd__help)
            opts="lock screens-off screens-on suspend help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__idle__subcmd__help__subcmd__help)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__idle__subcmd__help__subcmd__lock)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__idle__subcmd__help__subcmd__screens__subcmd__off)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__idle__subcmd__help__subcmd__screens__subcmd__on)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__idle__subcmd__help__subcmd__suspend)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 5 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__idle__subcmd__lock)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__idle__subcmd__screens__subcmd__off)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__idle__subcmd__screens__subcmd__on)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__idle__subcmd__suspend)
            opts="-h --on --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --on)
                    COMPREPLY=($(compgen -W "battery ac" -- "${cur}"))
                    return 0
                    ;;
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__launch)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__lid)
            opts="-h --color --help closed open"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__mirror)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__new__subcmd__display)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__night__subcmd__light)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__notification__subcmd__click)
            opts="-h --mako --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --mako)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__notification__subcmd__daemon)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__panel)
            opts="-h --color --help open close screenshot-region screenshot-display"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__quick)
            opts="-h --color --help dnd wifi bluetooth sound microphone keep-awake on off toggle state"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__style)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__timezone)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__wallpaper)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__waybar)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__hook__subcmd__workspaces)
            opts="-h --started --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__import)
            opts="-h --yes --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__night__subcmd__light)
            opts="-h --color --help on off toggle"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__notifications)
            opts="-h --color --help dnd status test import-swaync help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__notifications__subcmd__dnd)
            opts="-h --color --help on off toggle"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__notifications__subcmd__help)
            opts="dnd status test import-swaync help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__notifications__subcmd__help__subcmd__dnd)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__notifications__subcmd__help__subcmd__help)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__notifications__subcmd__help__subcmd__import__subcmd__swaync)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__notifications__subcmd__help__subcmd__status)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__notifications__subcmd__help__subcmd__test)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__notifications__subcmd__import__subcmd__swaync)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__notifications__subcmd__status)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__notifications__subcmd__test)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__open)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__power__subcmd__profile)
            opts="-h --color --help get set help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__power__subcmd__profile__subcmd__get)
            opts="-h --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__power__subcmd__profile__subcmd__help)
            opts="get set help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__power__subcmd__profile__subcmd__help__subcmd__get)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__power__subcmd__profile__subcmd__help__subcmd__help)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__power__subcmd__profile__subcmd__help__subcmd__set)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__power__subcmd__profile__subcmd__set)
            opts="-h --color --help power-saver balanced performance"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__record)
            opts="-h --stop --color --help region display"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__reset)
            opts="-h --device --collection --workspace --app --yes --overwrite --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --device)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --collection)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --workspace)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --app)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__screenshot)
            opts="-h --color --help region window display all"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__set)
            opts="-h --device --collection --workspace --app --host --shared --yes --overwrite --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --device)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --collection)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --workspace)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --app)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__show__subcmd__generated)
            opts="-h --color --help 10-input.conf 20-output.conf 30-appearance.conf 40-behavior.conf 50-bindings.conf 70-autostart.conf 75-bar.conf 80-hooks.conf 90-effects.conf"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__wallpaper)
            opts="-h --color --help next download help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 2 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__wallpaper__subcmd__download)
            opts="-h --yes --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__wallpaper__subcmd__help)
            opts="next download help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__wallpaper__subcmd__help__subcmd__download)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__wallpaper__subcmd__help__subcmd__help)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__wallpaper__subcmd__help__subcmd__next)
            opts=""
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 4 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
        sway__subcmd__things__subcmd__wallpaper__subcmd__next)
            opts="-h --device --due --color --help"
            if [[ ${cur} == -* || ${COMP_CWORD} -eq 3 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi
            case "${prev}" in
                --device)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                --color)
                    COMPREPLY=($(compgen -W "auto always never" -- "${cur}"))
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
    esac
}

if [[ "${BASH_VERSINFO[0]}" -eq 4 && "${BASH_VERSINFO[1]}" -ge 4 || "${BASH_VERSINFO[0]}" -gt 4 ]]; then
    complete -F _sway__things -o nosort -o bashdefault -o default sway-things
else
    complete -F _sway__things -o bashdefault -o default sway-things
fi
