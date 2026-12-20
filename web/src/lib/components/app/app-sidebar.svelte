<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import type { Component } from 'svelte';
	import CalendarDaysIcon from '@lucide/svelte/icons/calendar-days';
	import ChevronsUpDownIcon from '@lucide/svelte/icons/chevrons-up-down';
	import BookTextIcon from '@lucide/svelte/icons/book-text';
	import HouseIcon from '@lucide/svelte/icons/house';
	import SettingsIcon from '@lucide/svelte/icons/settings';
	import LogOutIcon from '@lucide/svelte/icons/log-out';
	import CalendarCheckIcon from '@lucide/svelte/icons/calendar-check';
	import MegaphoneIcon from '@lucide/svelte/icons/megaphone';
	import PackageIcon from '@lucide/svelte/icons/package';
	import BriefcaseIcon from '@lucide/svelte/icons/briefcase';
	import SheetIcon from '@lucide/svelte/icons/sheet';
	import ShieldCheckIcon from '@lucide/svelte/icons/shield-check';
	import IdCardIcon from '@lucide/svelte/icons/id-card';
	import UsersIcon from '@lucide/svelte/icons/users';
	import FolderKanbanIcon from '@lucide/svelte/icons/folder-kanban';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import LayoutGridIcon from '@lucide/svelte/icons/layout-grid';
	import { api, type Me } from '#lib/api.js';
	import { leaveDevice } from '#lib/register-queue.js';
	import * as Avatar from '#lib/components/ui/avatar/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { chooseLanguage, languageNames } from '#lib/language.js';
	import { getLocale, locales } from '#lib/paraglide/runtime.js';
	import LanguagesIcon from '@lucide/svelte/icons/languages';
	import SunMoonIcon from '@lucide/svelte/icons/sun-moon';
	import { currentTheme, followSystem, setTheme, type Theme } from '#lib/theme.js';
	import { onMount } from 'svelte';
	import * as Sidebar from '#lib/components/ui/sidebar/index.js';
	import SearchIcon from '@lucide/svelte/icons/search';
	import { searchDialog, searchShortcut } from '#lib/search-dialog.svelte.js';
	import NotificationBell from './notification-bell.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { menuGroups, SETTINGS, sections, visibleTabs } from '#lib/modules.js';

	let { me }: { me: Me } = $props();

	// l'icona di ogni voce, per la sua prima scheda
	const icons: Record<string, Component> = {
		'/(app)': HouseIcon,
		'/(app)/anagrafica': UsersIcon,
		'/(app)/soci': IdCardIcon,
		'/(app)/offerte': CalendarDaysIcon,
		'/(app)/prenotazioni': CalendarCheckIcon,
		'/(app)/avvisi': MegaphoneIcon,
		'/(app)/inventario': PackageIcon,
		'/(app)/staff': BriefcaseIcon,
		'/(app)/contabilita': BookTextIcon,
		'/(app)/progetti': FolderKanbanIcon,
		'/(app)/esportazioni': SheetIcon,
		'/(app)/impostazioni/organizzazione': SettingsIcon
	};
	const items = $derived(
		sections.flatMap((s) => {
			const tabs = visibleTabs(s.tabs, me);
			return tabs.length
				? [
						{
							key: s.tabs[0].route,
							route: tabs[0].route,
							routes: [...tabs.map((t) => t.route), ...(s.also ?? [])],
							// le sottovoci: le schede della voce (le impostazioni, in fondo, restano schede in cima)
							tabs: tabs.filter((t) => !t.advanced),
							label: s.label
						}
					]
				: [];
		})
	);
	type Item = (typeof items)[number];
	// i gruppi con le voci dei moduli accesi; quelle non elencate in `menuGroups` vanno nell'ultimo
	const groups = $derived.by(() => {
		const listed = menuGroups.flatMap((g) => g.keys);
		const out = menuGroups.map((g) => ({
			label: g.label,
			items: g.keys.flatMap((k) => items.filter((i) => i.key === k))
		}));
		out[out.length - 1].items.push(
			...items.filter((i) => i.key !== SETTINGS && !listed.includes(i.key))
		);
		return out.filter((g) => g.items.length > 0);
	});
	const settings = $derived(items.find((i) => i.key === SETTINGS));

	// le voci aperte a mano; quella della pagina attuale è sempre aperta
	let toggled = $state<Record<string, boolean>>({});
	const isOpen = (item: Item) => toggled[item.key] ?? isActive(item.routes);

	/** L'icona caricata dall'ente; senza, c'è l'iniziale. */
	const siteIcon = $derived(page.data.site?.theme?.icon);
	const sidebar = Sidebar.useSidebar();
	const initials = $derived(`${me.first_name[0] ?? ''}${me.last_name[0] ?? ''}`.toUpperCase());

	// la voce resta evidenziata in tutte le sue schede e nelle pagine interne (scheda persona…)
	const isActive = (routes: string[]) =>
		routes.some(
			(r) => page.route.id === r || (r !== '/(app)' && !!page.route.id?.startsWith(`${r}/`))
		);

	// la sottovoce attiva è la scheda col percorso più lungo che contiene la pagina
	// (nelle altre pagine della voce, come la scheda di una persona, la prima)
	const activeTab = (item: Item) =>
		item.tabs
			.map((t) => t.route)
			.filter((r) => page.route.id === r || !!page.route.id?.startsWith(`${r}/`))
			.sort((a, b) => b.length - a.length)[0] ?? (isActive(item.routes) ? item.route : undefined);

	async function logout() {
		await leaveDevice(me);
		await api('/auth/logout', { method: 'POST' });
		await goto(resolve('/login'));
	}
	// il nome dell'ente, non l'indirizzo tecnico
	const orgName = $derived(page.data.site?.name || me.tenant_slug);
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

{#snippet entry(item: Item)}
	{@const Icon = icons[item.key] ?? LayoutGridIcon}
	{@const nested = item.tabs.length > 1 && item.key !== SETTINGS}
	{@const open = nested && isOpen(item)}
	<Sidebar.MenuItem>
		<Sidebar.MenuButton
			isActive={isActive(item.routes)}
			class="h-9 text-[15px] data-[active=true]:font-semibold [&>svg]:text-primary"
		>
			{#snippet child({ props })}
				<a
					href={resolve(item.route as '/(app)')}
					{...props}
					aria-current={isActive(item.routes) ? 'page' : undefined}
					onclick={() => sidebar.setOpenMobile(false)}
				>
					<Icon />
					<span>{item.label()}</span>
				</a>
			{/snippet}
		</Sidebar.MenuButton>
		{#if nested}
			<Sidebar.MenuAction
				class="top-2.5"
				aria-expanded={open}
				aria-label={m.nav_expand({ section: item.label() })}
				onclick={() => (toggled = { ...toggled, [item.key]: !open })}
			>
				<ChevronRightIcon class={['transition-transform', open && 'rotate-90']} />
			</Sidebar.MenuAction>
		{/if}
		{#if open}
			{@const current = activeTab(item)}
			<Sidebar.MenuSub>
				{#each item.tabs as tab (tab.route)}
					<Sidebar.MenuSubItem>
						<Sidebar.MenuSubButton isActive={tab.route === current}>
							{#snippet child({ props })}
								<a
									href={resolve(tab.route as '/(app)')}
									{...props}
									aria-current={tab.route === current ? 'page' : undefined}
									onclick={() => sidebar.setOpenMobile(false)}>{tab.label()}</a
								>
							{/snippet}
						</Sidebar.MenuSubButton>
					</Sidebar.MenuSubItem>
				{/each}
			</Sidebar.MenuSub>
		{/if}
	</Sidebar.MenuItem>
{/snippet}

<Sidebar.Root>
	<Sidebar.Header>
		<div class="flex items-center gap-2.5 px-2 py-1.5">
			{#if siteIcon}
				<img src="/api/site/icon?v={siteIcon}" alt="" class="size-8 shrink-0 rounded-lg" />
			{:else}
				<span
					class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-sm font-bold text-primary-foreground uppercase"
					aria-hidden="true">{orgName.slice(0, 1)}</span
				>
			{/if}
			<div class="flex min-w-0 flex-1 flex-col">
				<span class="truncate text-[15px] leading-tight font-semibold text-primary" title={orgName}
					>{orgName}</span
				>
				<span class="truncate text-xs text-muted-foreground">{m.app_name()}</span>
			</div>
			<NotificationBell />
		</div>
	</Sidebar.Header>
	<Sidebar.Content>
		{#each groups as group, g (g)}
			<Sidebar.Group>
				{#if group.label}<Sidebar.GroupLabel>{group.label()}</Sidebar.GroupLabel>{/if}
				<Sidebar.GroupContent>
					<Sidebar.Menu>
						{#if g === 0 && me.permissions.includes('person.read')}
							<Sidebar.MenuItem>
								<Sidebar.MenuButton
									onclick={() => {
										sidebar.setOpenMobile(false);
										searchDialog.open = true;
									}}
									class="text-muted-foreground"
								>
									<SearchIcon />
									<span>{m.search_open()}</span>
									<kbd class="ml-auto hidden text-xs md:inline">{searchShortcut()}</kbd>
								</Sidebar.MenuButton>
							</Sidebar.MenuItem>
						{/if}
						{#each group.items as item (item.key)}
							{@render entry(item)}
						{/each}
					</Sidebar.Menu>
				</Sidebar.GroupContent>
			</Sidebar.Group>
		{/each}
	</Sidebar.Content>
	<Sidebar.Footer>
		<Sidebar.Menu>
			{#if settings}{@render entry(settings)}{/if}
			<Sidebar.MenuItem>
				<DropdownMenu.Root>
					<DropdownMenu.Trigger>
						{#snippet child({ props })}
							<Sidebar.MenuButton size="lg" {...props}>
								<Avatar.Root class="size-8">
									<Avatar.Fallback>{initials}</Avatar.Fallback>
								</Avatar.Root>
								<div class="grid flex-1 text-left text-sm leading-tight">
									<span class="truncate font-medium" title="{me.first_name} {me.last_name}"
										>{me.first_name} {me.last_name}</span
									>
									<span class="truncate text-xs text-muted-foreground" title={me.email}
										>{me.email}</span
									>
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
							<DropdownMenu.Item onSelect={() => goto(resolve('/(app)/sicurezza'))}>
								<ShieldCheckIcon />
								{m.security_title()}
							</DropdownMenu.Item>
							<DropdownMenu.Sub>
								<DropdownMenu.SubTrigger>
									<LanguagesIcon />
									{m.language()}
								</DropdownMenu.SubTrigger>
								<DropdownMenu.SubContent>
									<DropdownMenu.RadioGroup
										value={getLocale()}
										onValueChange={(l) => chooseLanguage(l)}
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
