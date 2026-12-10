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
	import PackageIcon from '@lucide/svelte/icons/package';
	import BriefcaseIcon from '@lucide/svelte/icons/briefcase';
	import SheetIcon from '@lucide/svelte/icons/sheet';
	import ShieldCheckIcon from '@lucide/svelte/icons/shield-check';
	import IdCardIcon from '@lucide/svelte/icons/id-card';
	import UsersIcon from '@lucide/svelte/icons/users';
	import { api, type Me } from '#lib/api.js';
	import { leaveDevice } from '#lib/register-queue.js';
	import * as Avatar from '#lib/components/ui/avatar/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { chooseLanguage, languageNames } from '#lib/language.js';
	import { getLocale, locales } from '#lib/paraglide/runtime.js';
	import LanguagesIcon from '@lucide/svelte/icons/languages';
	import * as Sidebar from '#lib/components/ui/sidebar/index.js';
	import GlobalSearch from './global-search.svelte';
	import NotificationBell from './notification-bell.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { sections, visibleTabs } from '#lib/modules.js';

	let { me }: { me: Me } = $props();

	// l'icona di ogni voce, per la sua prima scheda
	const icons: Record<string, Component> = {
		'/(app)': HouseIcon,
		'/(app)/persone': UsersIcon,
		'/(app)/soci': IdCardIcon,
		'/(app)/offerte': CalendarDaysIcon,
		'/(app)/prenotazioni': CalendarCheckIcon,
		'/(app)/inventario': PackageIcon,
		'/(app)/staff': BriefcaseIcon,
		'/(app)/contabilita': BookTextIcon,
		'/(app)/esportazioni': SheetIcon,
		'/(app)/impostazioni/organizzazione': SettingsIcon
	};
	const items = $derived(
		sections.flatMap((s) => {
			const tabs = visibleTabs(s.tabs, me.hidden_modules);
			return tabs.length
				? [
						{
							key: s.tabs[0].route,
							route: tabs[0].route,
							routes: tabs.map((t) => t.route),
							label: s.label
						}
					]
				: [];
		})
	);
	const sidebar = Sidebar.useSidebar();
	const initials = $derived(`${me.first_name[0] ?? ''}${me.last_name[0] ?? ''}`.toUpperCase());

	// la voce resta evidenziata in tutte le sue schede e nelle pagine interne (scheda persona…)
	const isActive = (routes: string[]) =>
		routes.some(
			(r) => page.route.id === r || (r !== '/(app)' && !!page.route.id?.startsWith(`${r}/`))
		);

	async function logout() {
		await leaveDevice();
		await api('/auth/logout', { method: 'POST' });
		await goto(resolve('/login'));
	}
</script>

<Sidebar.Root>
	<Sidebar.Header>
		<div class="flex items-center gap-2.5 px-2 py-1.5">
			<span
				class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-sm font-bold text-primary-foreground uppercase"
				aria-hidden="true">{me.tenant_slug.slice(0, 1)}</span
			>
			<div class="flex min-w-0 flex-1 flex-col">
				<span class="truncate text-[15px] leading-tight font-semibold text-primary"
					>{me.tenant_slug}</span
				>
				<span class="truncate text-xs text-muted-foreground">{m.app_name()}</span>
			</div>
			<NotificationBell />
		</div>
	</Sidebar.Header>
	<Sidebar.Content>
		<Sidebar.Group>
			<Sidebar.GroupLabel>{m.nav_sections()}</Sidebar.GroupLabel>
			<Sidebar.GroupContent>
				<Sidebar.Menu>
					<Sidebar.MenuItem><GlobalSearch /></Sidebar.MenuItem>
					{#each items as item (item.key)}
						{@const Icon = icons[item.key]}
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
						</Sidebar.MenuItem>
					{/each}
				</Sidebar.Menu>
			</Sidebar.GroupContent>
		</Sidebar.Group>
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
									<span class="truncate font-medium">{me.first_name} {me.last_name}</span>
									<span class="truncate text-xs text-muted-foreground">{me.email}</span>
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
