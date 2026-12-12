<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { onMount, type Component } from 'svelte';
	import BuildingIcon from '@lucide/svelte/icons/building-2';
	import ChevronsUpDownIcon from '@lucide/svelte/icons/chevrons-up-down';
	import HistoryIcon from '@lucide/svelte/icons/history';
	import KeyRoundIcon from '@lucide/svelte/icons/key-round';
	import LanguagesIcon from '@lucide/svelte/icons/languages';
	import LogOutIcon from '@lucide/svelte/icons/log-out';
	import ShieldAlertIcon from '@lucide/svelte/icons/shield-alert';
	import SunMoonIcon from '@lucide/svelte/icons/sun-moon';
	import UserIcon from '@lucide/svelte/icons/user';
	import UsersIcon from '@lucide/svelte/icons/users';
	import { api, type Schemas } from '#lib/api.js';
	import * as Avatar from '#lib/components/ui/avatar/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Sidebar from '#lib/components/ui/sidebar/index.js';
	import { languageNames } from '#lib/language.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale, isLocale, locales, setLocale } from '#lib/paraglide/runtime.js';
	import { currentTheme, followSystem, setTheme, type Theme } from '#lib/theme.js';

	/** La barra laterale della console, come quella dell'ente: voci, e in fondo l'operatore. */
	let { me }: { me: Schemas['OperatorMe'] } = $props();

	type Item = { route: string; label: () => string; icon: Component };
	const groups: { label?: () => string; items: Item[] }[] = [
		{
			items: [
				{
					route: '/console/(area)',
					label: m.console_nav_tenants,
					icon: BuildingIcon
				},
				{
					route: '/console/(area)/recuperi',
					label: m.arec_list,
					icon: KeyRoundIcon
				},
				{
					route: '/console/(area)/accessi-falliti',
					label: m.console_nav_failures,
					icon: ShieldAlertIcon
				}
			]
		},
		{
			label: m.console_nav_platform,
			items: [
				{
					route: '/console/(area)/operatori',
					label: m.console_nav_operators,
					icon: UsersIcon
				},
				{
					route: '/console/(area)/registro',
					label: m.console_nav_log,
					icon: HistoryIcon
				}
			]
		}
	];
	// «Enti» resta evidenziata anche sulle schede e sui moduli degli enti
	const isActive = (route: string) =>
		page.route.id === route ||
		(route === '/console/(area)' && !!page.route.id?.startsWith('/console/(area)/enti'));

	const sidebar = Sidebar.useSidebar();
	const initials = $derived(
		me.name
			.split(/\s+/)
			.slice(0, 2)
			.map((w) => w[0] ?? '')
			.join('')
			.toUpperCase()
	);

	async function logout() {
		await api('/platform/logout', { method: 'POST' });
		await goto(resolve('/console/accesso'));
	}
	let theme = $state<Theme>('sistema');
	onMount(() => {
		theme = currentTheme();
		return followSystem();
	});
	const themes: [Theme, () => string][] = [
		['chiaro', m.theme_light],
		['scuro', m.theme_dark],
		['sistema', m.theme_system]
	];
</script>

<Sidebar.Root>
	<Sidebar.Header>
		<div class="flex items-center gap-2.5 px-2 py-1.5">
			<span
				class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-sm font-bold text-primary-foreground"
				aria-hidden="true">C</span
			>
			<div class="flex min-w-0 flex-1 flex-col">
				<span class="truncate text-[15px] leading-tight font-semibold text-primary"
					>{m.console_title()}</span
				>
				<span class="truncate text-xs text-muted-foreground">{m.app_name()}</span>
			</div>
		</div>
	</Sidebar.Header>
	<Sidebar.Content>
		{#each groups as group, g (g)}
			<Sidebar.Group>
				{#if group.label}<Sidebar.GroupLabel>{group.label()}</Sidebar.GroupLabel>{/if}
				<Sidebar.GroupContent>
					<Sidebar.Menu>
						{#each group.items as item (item.route)}
							{@const Icon = item.icon}
							<Sidebar.MenuItem>
								<Sidebar.MenuButton
									isActive={isActive(item.route)}
									class="h-9 text-[15px] data-[active=true]:font-semibold [&>svg]:text-primary"
								>
									{#snippet child({ props })}
										<a
											href={resolve(item.route as '/console/(area)')}
											{...props}
											aria-current={isActive(item.route) ? 'page' : undefined}
											onclick={() => sidebar.setOpenMobile(false)}
										>
											<Icon />
											<span>{item.label()}</span>
										</a>
									{/snippet}
								</Sidebar.MenuButton>
							</Sidebar.MenuItem>
						{/each}
					</Sidebar.Menu>
				</Sidebar.GroupContent>
			</Sidebar.Group>
		{/each}
	</Sidebar.Content>
	<Sidebar.Footer>
		<Sidebar.Menu>
			<Sidebar.MenuItem>
				<DropdownMenu.Root>
					<DropdownMenu.Trigger>
						{#snippet child({ props })}
							<Sidebar.MenuButton size="lg" {...props}>
								<Avatar.Root class="size-8">
									<Avatar.Fallback>{initials}</Avatar.Fallback>
								</Avatar.Root>
								<div class="grid flex-1 text-left text-sm leading-tight">
									<span class="truncate font-medium" title={me.name}>{me.name}</span>
									<span class="truncate text-xs text-muted-foreground">{m.console_operator()}</span>
								</div>
								<ChevronsUpDownIcon class="ml-auto" />
							</Sidebar.MenuButton>
						{/snippet}
					</DropdownMenu.Trigger>
					<DropdownMenu.Content
						side="top"
						align="start"
						class="w-(--bits-dropdown-menu-anchor-width)"
					>
						<DropdownMenu.Group>
							<DropdownMenu.Item
								onSelect={() => {
									sidebar.setOpenMobile(false);
									goto(resolve('/console/(area)/profilo'));
								}}
							>
								<UserIcon />
								{m.console_profile()}
							</DropdownMenu.Item>
							<DropdownMenu.Sub>
								<DropdownMenu.SubTrigger>
									<LanguagesIcon />
									{m.language()}
								</DropdownMenu.SubTrigger>
								<DropdownMenu.SubContent>
									<DropdownMenu.RadioGroup
										value={getLocale()}
										onValueChange={(l) => isLocale(l) && setLocale(l)}
									>
										{#each locales as l (l)}
											<DropdownMenu.RadioItem value={l}>{languageNames[l]}</DropdownMenu.RadioItem>
										{/each}
									</DropdownMenu.RadioGroup>
								</DropdownMenu.SubContent>
							</DropdownMenu.Sub>
							<DropdownMenu.Sub>
								<DropdownMenu.SubTrigger>
									<SunMoonIcon />
									{m.theme()}
								</DropdownMenu.SubTrigger>
								<DropdownMenu.SubContent>
									<DropdownMenu.RadioGroup
										value={theme}
										onValueChange={(t) => setTheme((theme = t as Theme))}
									>
										{#each themes as [value, label] (value)}
											<DropdownMenu.RadioItem {value}>{label()}</DropdownMenu.RadioItem>
										{/each}
									</DropdownMenu.RadioGroup>
								</DropdownMenu.SubContent>
							</DropdownMenu.Sub>
							<DropdownMenu.Item onSelect={logout}>
								<LogOutIcon />
								{m.logout()}
							</DropdownMenu.Item>
						</DropdownMenu.Group>
					</DropdownMenu.Content>
				</DropdownMenu.Root>
			</Sidebar.MenuItem>
		</Sidebar.Menu>
	</Sidebar.Footer>
</Sidebar.Root>
