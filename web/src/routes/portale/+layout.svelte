<script lang="ts">
	import CalendarPlusIcon from '@lucide/svelte/icons/calendar-plus';
	import CircleUserRoundIcon from '@lucide/svelte/icons/circle-user-round';
	import ClipboardPenIcon from '@lucide/svelte/icons/clipboard-pen';
	import HouseIcon from '@lucide/svelte/icons/house';
	import WalletIcon from '@lucide/svelte/icons/wallet';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import NotificationBell from '#lib/components/app/notification-bell.svelte';
	import PaymentReturn from '#lib/components/app/payment-return.svelte';
	import { applyAccountLanguage } from '#lib/language.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import FamilySwitch from './family-switch.svelte';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();
	$effect(() => applyAccountLanguage(data.me));

	// le cinque voci: barra in basso sul telefono, in alto sul computer (docs/portale-struttura.md)
	const items = [
		{ href: resolve('/portale'), label: m.portal_nav_home, icon: HouseIcon, also: [] },
		{
			href: resolve('/portale/iscrizioni'),
			label: m.portal_nav_enrollments,
			icon: ClipboardPenIcon,
			also: [resolve('/portale/iscrizione')]
		},
		{
			href: resolve('/portale/prenotazioni'),
			label: m.portal_nav_bookings,
			icon: CalendarPlusIcon,
			also: [resolve('/portale/prenota')]
		},
		{
			href: resolve('/portale/pagamenti'),
			label: m.portal_nav_payments,
			icon: WalletIcon,
			also: [resolve('/portale/730')]
		},
		{
			href: resolve('/portale/profilo'),
			label: m.portal_nav_profile,
			icon: CircleUserRoundIcon,
			also: ['/portale/persona', '/portale/dati']
		}
	];
	const active = (i: (typeof items)[number]) => {
		const path = page.url.pathname;
		if (i.href === resolve('/portale')) return path === i.href || path === `${i.href}/`;
		return [i.href, ...i.also].some((h) => path === h || path.startsWith(`${h}/`));
	};
	// il selettore solo dove la scelta conta: home, pagamenti, prenotazioni e iscrizioni filtrano, iscrizione e prenotazione
	// di un'attività o di uno spazio propongono la persona
	const switchable = $derived.by(() => {
		const path = page.url.pathname.replace(/\/$/, '');
		return (
			data.family.length > 1 &&
			(path === '/portale' ||
				path === '/portale/pagamenti' ||
				path === '/portale/prenotazioni' ||
				path === '/portale/iscrizioni' ||
				path.startsWith('/portale/iscrizione/') ||
				(path === '/portale/prenota' && page.url.searchParams.has('spazio')))
		);
	});
</script>

<div class="min-h-dvh bg-background pb-[calc(4.5rem+env(safe-area-inset-bottom))] md:pb-0">
	<a
		href="#contenuto"
		class="sr-only focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-50 focus:rounded-md focus:bg-card focus:px-3 focus:py-2 focus:shadow"
	>
		{m.skip_to_content()}
	</a>
	<header class="sticky top-0 z-30 border-b bg-card">
		<div
			class={cn(
				'mx-auto flex min-h-14 items-center gap-2 px-4',
				page.data.wide ? 'max-w-6xl' : 'max-w-3xl'
			)}
		>
			<a
				href={resolve('/portale')}
				class="flex-1 truncate rounded-sm font-[650] outline-none focus-visible:ring-[3px] focus-visible:ring-ring"
				>{data.site.name}</a
			>
			<nav aria-label={m.portal_nav()} class="hidden items-center gap-1 md:flex">
				{#each items as i (i.href)}
					<a
						href={i.href}
						aria-current={active(i) ? 'page' : undefined}
						class={cn(
							'flex min-h-11 items-center rounded-md px-3 text-sm font-medium outline-none hover:bg-muted focus-visible:ring-[3px] focus-visible:ring-ring',
							active(i) && 'bg-selected'
						)}>{i.label()}</a
					>
				{/each}
			</nav>
			<NotificationBell />
		</div>
	</header>
	<main
		id="contenuto"
		tabindex="-1"
		class={cn(
			'mx-auto flex flex-col gap-5 px-4 py-5 outline-none md:py-8',
			// gli elenchi di card (iscrizioni, prenotazioni) usano la larghezza, il resto resta stretto
			page.data.wide ? 'max-w-6xl' : 'max-w-3xl'
		)}
	>
		<PaymentReturn />
		{#if switchable}<FamilySwitch family={data.family} />{/if}
		{@render children()}
	</main>
	<nav
		aria-label={m.portal_nav()}
		class="fixed inset-x-0 bottom-0 z-30 grid grid-cols-5 border-t bg-card pb-[env(safe-area-inset-bottom)] md:hidden"
	>
		{#each items as i (i.href)}
			<a
				href={i.href}
				aria-current={active(i) ? 'page' : undefined}
				class={cn(
					'flex min-h-16 flex-col items-center justify-center gap-1 text-xs font-medium text-muted-foreground outline-none focus-visible:ring-[3px] focus-visible:ring-ring focus-visible:ring-inset',
					active(i) && 'text-primary'
				)}
			>
				<i.icon class="size-6" aria-hidden="true" />
				{i.label()}
			</a>
		{/each}
	</nav>
</div>
