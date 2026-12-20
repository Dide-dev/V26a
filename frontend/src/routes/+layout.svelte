<!--
    This program has been developed by students from the bachelor Computer Science at
    Utrecht University within the Software Project course.
    © Copyright Utrecht University (Department of Information and Computing Sciences)
-->

<script lang="ts">
    import './layout.css';
    import favicon from '$lib/assets/favicon.png';
    import { m } from '$lib/paraglide/messages.js';
    import Navigation from './Navigation.svelte';
    import { NavLink } from '$lib/navigation';
    import Footer from './Footer.svelte';
    import { FooterLink } from '$lib/footer';
    import { afterNavigate } from '$app/navigation';
    import { getLocale, locales, localizeHref } from '$lib/paraglide/runtime.js';
    import { page } from '$app/state';
    import { Tween } from 'svelte/motion';
    import { getUserInfo } from '$lib/api-wrapper/sessions';
    import { onMount } from 'svelte';
    import { setUIState, UIState } from '$lib/context/ui.svelte';

    let { children } = $props();
    let userInfo = $state(getUserInfo());
    let errors: string[] = $state([]);

    // Retrieve userinfo after navigating to another page (refreshes nav-bar).
    afterNavigate(() => {
        const newUserInfo = getUserInfo();
        if (JSON.stringify(newUserInfo) !== JSON.stringify(userInfo)) {
            userInfo = newUserInfo;
            window.location.reload();
        }
    });

    function handleWindowError(event: Event) {
        if (event instanceof ErrorEvent && typeof event?.error?.message === 'string') {
            errors.push(event.error.message);
        }
    }
    function handleError(err: PromiseRejectionEvent) {
        if (typeof err?.reason?.message === 'string') {
            errors.push(err.reason.message);
        }
    }

    let leftLinks: NavLink[] = $derived.by(() => {
        let result: NavLink[] = [
            new NavLink({
                defaultHref: '/',
                text: m.home()
            })
        ];

        // Trees
        if (userInfo === null) {
            result.push(
                new NavLink({
                    defaultHref: '/trees',
                    text: m.allTrees()
                })
            );
        } else {
            result.push(
                new NavLink({
                    defaultHref: '/trees',
                    text: m.trees(),
                    children: [
                        {
                            href: '/trees',
                            text: m.allTrees()
                        },
                        {
                            href: '/trees/me',
                            text: m.myTrees()
                        },
                        {
                            href: '/trees/add',
                            text: m.createTree()
                        }
                    ]
                })
            );
        }

        // Classrooms
        let classroomsNav = new NavLink({
            defaultHref: '/classrooms/join',
            text: m.classrooms(),
            props: { width: 'lg', localeSwitch: false }
        });
        classroomsNav.children.push({
            href: '/classrooms/join',
            text: m.joinClassroom()
        });
        classroomsNav.children.push({
            href: '/classrooms/student',
            text: m.joinedClassrooms()
        });
        if (userInfo !== null) {
            classroomsNav.children.push({
                href: '/classrooms/teacher',
                text: m.myClassrooms()
            });
            classroomsNav.children.push({
                href: '/classrooms/add',
                text: m.createClassroom()
            });
        }
        result.push(classroomsNav);

        // Admin
        if (userInfo !== null && userInfo.accountType == 'admin') {
            result.push(
                new NavLink({
                    defaultHref: '/admin/users',
                    text: m.admin(),
                    children: [
                        {
                            href: '/admin/users',
                            text: m.userList()
                        },
                        {
                            href: '/admin/metadata',
                            text: 'Metadata'
                        },
                        {
                            href: '/admin/feedback',
                            text: 'Feedback'
                        }
                    ]
                })
            );
        }

        return result;
    });
    let rightLinks: NavLink[] = $derived.by(() => {
        let result: NavLink[];

        if (userInfo !== null) {
            result = [
                new NavLink({
                    defaultHref: '/me',
                    text: m.account(),
                    props: {
                        width: 'th',
                        localeSwitch: false
                    },
                    children: [
                        {
                            href: '/me',
                            text: m.profile()
                        },
                        {
                            href: '/logout',
                            text: m.logout()
                        }
                    ]
                })
            ];
        } else {
            result = [
                new NavLink({
                    defaultHref: '/login',
                    text: m.account(),
                    props: {
                        width: 'th',
                        localeSwitch: false
                    },
                    children: [
                        {
                            href: '/login',
                            text: m.login()
                        },
                        {
                            href: '/registration',
                            text: m.register()
                        }
                    ]
                })
            ];
        }

        result.push(
            new NavLink({
                defaultHref: page.url.href,
                text: getLocale(),
                props: {
                    width: 'xt',
                    localeSwitch: true
                },
                children: locales
                    .filter((locale) => locale !== getLocale())
                    .map((locale) => {
                        return {
                            href: localizeHref(page.url.href, { locale }),
                            text: locale
                        };
                    })
            })
        );

        return result;
    });

    const footerLinks: FooterLink[] = [
        new FooterLink({
            href: '/privacy',
            text: m.privacy()
        }),
        new FooterLink({
            href: '/conditions',
            text: m.conditions()
        }),
        new FooterLink({
            href: '/colophon',
            text: m.colophon()
        }),
        new FooterLink({
            href: '/feedback',
            text: m.feedback()
        }),
        new FooterLink({
            href: '/api-docs/',
            text: m.apiDocs(),
            target: '_blank',
            localized: false
        }),
        new FooterLink({
            href: 'https://github.com/Dide-dev/V26a',
            text: m.github(),
            target: '_blank',
            localized: false
        }),
        new FooterLink({
            href: 'https://softwareprojecten.sites.uu.nl/',
            text: m.otherProjects(),
            target: '_blank',
            localized: false
        })
    ];

    let offsets: Tween<number>[] = $state([]);
    let offset = $derived(offsets.reduce((acc, curr) => acc + curr.current, 0));

    const uiState = new UIState();
    setUIState(uiState);

    onMount(() => {
        uiState.minimize();
    });
</script>

<svelte:head><link rel="icon" href={favicon} /><title>BOOM!</title></svelte:head>

{#if uiState.visible}
    <Navigation {leftLinks} {rightLinks} bind:offsets />
{/if}

<main style="margin-top: {offset}px;" class="flex-auto">
    {@render children()}
</main>

<svelte:window
    onkeydown={(event: KeyboardEvent) => {
        if (event.key === 'Escape') {
            uiState.minimize();
        } else if (event.key === 'f') {
            uiState.toggle();
        }
    }}
    onerror={handleWindowError}
    onunhandledrejection={handleError}
/>

{#if errors.length > 0}
    <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50">
        {#each errors as err (err)}
            <div class="flex flex-col gap-2 rounded bg-neutral-500 p-4 text-red-800">
                <b>{m.unexpectedErrorOccurred()}</b>
                <b>{err}</b>
                <button
                    class="rounded bg-blue-800 px-3 py-1 text-white"
                    onclick={() => errors.shift()}>{m.close()}</button
                >
            </div>
        {/each}
    </div>
{/if}

{#if uiState.visible}
    <Footer links={footerLinks} />
{/if}

<!-- Necessary to have svelte-kit load in the pages of the other locales. -->
<div class="hidden">
    {#each locales as locale (locale)}
        <a href={localizeHref(page.url.href, { locale })}>{locale}</a>
    {/each}
</div>
