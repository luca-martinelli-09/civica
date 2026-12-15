<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import NotificationBell from '#lib/components/app/notification-bell.svelte';
	import PaymentReturn from '#lib/components/app/payment-return.svelte';
	import { applyAccountLanguage } from '#lib/language.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import FamilyAvatar from './family-avatar.svelte';
	import FamilySwitch from './family-switch.svelte';
	import { isActive, items, more } from './nav.js';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();
	$effect(() => applyAccountLanguage(data.me));

	const path = $derived(page.url.pathname.replace(/(.)\/$/, '$1'));
	const self = $derived(data.family.find((p) => p.relation === 'self'));
	const me = $derived(
		self ?? { id: data.me.account_id, first_name: data.me.first_name, last_name: data.me.last_name }
	);
	const bar = [...items.filter((i) => i.bar), more];
	// il selettore solo dove la scelta conta: panoramica, le mie attività, pagamenti e documenti
	// filtrano, iscrizione e prenotazione di un'attività o di uno spazio propongono la persona
	const switchable = $derived(
		data.family.length > 1 &&
			(['/portale', '/portale/agenda', '/portale/pagamenti', '/portale/documenti'].includes(path) ||
				path.startsWith('/portale/iscrizione/') ||
				(path === '/portale/prenota' && page.url.searchParams.has('spazio')))
	);
	const link =
		'outline-none focus-visible:ring-[3px] focus-visible:ring-ring focus-visible:ring-inset';
</script>

<div
	class="min-h-dvh bg-background pb-[calc(4.5rem+env(safe-area-inset-bottom))] md:grid md:grid-cols-[16rem_minmax(0,1fr)] md:pb-0"
>
	<a
		href="#contenuto"
		class="sr-only focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-50 focus:rounded-md focus:bg-card focus:px-3 focus:py-2 focus:shadow"
	>
		{m.skip_to_content()}
	</a>

	<!-- computer: il menu a sinistra, fisso, con l'ente in cima e chi accede in fondo -->
	<aside
		class="sticky top-0 hidden h-dvh flex-col gap-6 border-r bg-card px-3 py-5 text-card-foreground md:flex"
	>
		<a href={resolve('/portale')} class={cn('flex items-center gap-3 rounded-lg px-2 py-1', link)}>
			<span
				class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-primary/10 font-display text-xl text-primary"
				aria-hidden="true">{data.site.name.trim()[0]?.toUpperCase()}</span
			>
			<span class="line-clamp-2 text-sm leading-tight font-semibold">{data.site.name}</span>
		</a>
		<nav aria-label={m.portal_nav()} class="flex flex-col gap-0.5">
			{#each items as i (i.href)}
				{@const on = isActive(i, path)}
				<!-- eslint-disable svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() (nav.ts o chi chiama) -->
				<a
					href={i.href}
					aria-current={on ? 'page' : undefined}
					class={cn(
						'flex min-h-11 items-center gap-3 rounded-lg px-3 text-sm font-medium text-muted-foreground hover:bg-muted hover:text-foreground',
						on && 'bg-selected text-foreground',
						link
					)}
				>
					<i.icon class={cn('size-[1.125rem] shrink-0', on && 'text-primary')} aria-hidden="true" />
					<span class="truncate">{i.label()}</span>
				</a>
				<!-- eslint-enable svelte/no-navigation-without-resolve -->
			{/each}
		</nav>
		<a
			href={resolve('/portale/profilo')}
			aria-current={path === '/portale/profilo' ? 'page' : undefined}
			class={cn(
				'mt-auto flex items-center gap-3 rounded-lg border px-3 py-2.5 hover:bg-muted',
				path === '/portale/profilo' && 'bg-selected',
				link
			)}
		>
			<FamilyAvatar person={me} family={data.family} size={36} />
			<span class="flex min-w-0 flex-1 flex-col">
				<span class="truncate text-sm font-semibold">{me.first_name} {me.last_name}</span>
				<span class="text-xs text-muted-foreground">{m.portal_personal_area()}</span>
			</span>
			<ChevronRightIcon class="size-4 text-muted-foreground" aria-hidden="true" />
		</a>
	</aside>

	<div class="flex min-w-0 flex-col">
		<!-- telefono: barra in alto con l'ente; computer: campanello e profilo in alto a destra -->
		<header
			class="sticky top-0 z-30 flex min-h-14 items-center gap-2 border-b bg-card px-4 md:static md:border-0 md:bg-transparent md:px-8 md:pt-4"
		>
			<a
				href={resolve('/portale')}
				class={cn('min-w-0 flex-1 truncate rounded-sm font-[650] md:invisible', link)}
				>{data.site.name}</a
			>
			<NotificationBell />
			<a
				href={resolve('/portale/profilo')}
				aria-label={m.portal_nav_profile()}
				class={cn('rounded-full p-0.5', link)}
			>
				<FamilyAvatar person={me} family={data.family} size={32} />
			</a>
		</header>
		<main
			id="contenuto"
			tabindex="-1"
			class={cn(
				'mx-auto flex w-full flex-col gap-5 px-4 py-5 outline-none md:px-8 md:pt-0 md:pb-10',
				// le pagine del portale usano la larghezza, i moduli a passi e le schede restano stretti
				page.data.wide ? 'max-w-6xl' : 'max-w-3xl'
			)}
		>
			<PaymentReturn />
			{#if switchable}<FamilySwitch family={data.family} />{/if}
			{@render children()}
		</main>
	</div>

	<nav
		aria-label={m.portal_nav()}
		class="fixed inset-x-0 bottom-0 z-30 grid grid-cols-5 border-t bg-card pb-[env(safe-area-inset-bottom)] md:hidden"
	>
		{#each bar as i (i.href)}
			{@const on = isActive(i, path)}
			<!-- eslint-disable svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() (nav.ts o chi chiama) -->
			<a
				href={i.href}
				aria-current={on ? 'page' : undefined}
				class={cn(
					'flex min-h-16 flex-col items-center justify-center gap-1 text-[0.6875rem] font-medium text-muted-foreground',
					on && 'text-primary',
					link
				)}
			>
				<i.icon class="size-6" aria-hidden="true" />
				{(i.short ?? i.label)()}
			</a>
			<!-- eslint-enable svelte/no-navigation-without-resolve -->
		{/each}
	</nav>
</div>
