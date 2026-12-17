<script lang="ts">
	import { onMount } from 'svelte';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import NotificationBell from '#lib/components/app/notification-bell.svelte';
	import PaymentReturn from '#lib/components/app/payment-return.svelte';
	import { applyAccountLanguage } from '#lib/language.js';
	import { m } from '#lib/paraglide/messages.js';
	import { followSystem } from '#lib/theme.js';
	import { cn } from '#lib/utils.js';
	import { IsMobile } from '#lib/hooks/is-mobile.svelte.js';
	import { formView } from '#lib/form-view.svelte.js';
	import FamilyAvatar from './family-avatar.svelte';
	import { isActive, items, more } from './nav.js';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();
	$effect(() => applyAccountLanguage(data.me));
	onMount(followSystem);

	const path = $derived(page.url.pathname.replace(/(.)\/$/, '$1'));
	const self = $derived(data.family.find((p) => p.relation === 'self'));
	const me = $derived(
		self ?? { id: data.me.account_id, first_name: data.me.first_name, last_name: data.me.last_name }
	);
	// un campanello solo: quello della testata del telefono o quello del menu del computer
	const mobile = new IsMobile();
	const bar = [...items.filter((i) => i.bar), more];
	const link =
		'outline-none focus-visible:ring-[3px] focus-visible:ring-ring focus-visible:ring-inset';
</script>

<div
	class="min-h-dvh bg-background pb-[calc(5.5rem+env(safe-area-inset-bottom))] md:grid md:grid-cols-[16rem_minmax(0,1fr)] md:pb-0"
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
		<div class="flex items-center gap-1">
			<a
				href={resolve('/portale')}
				class={cn('flex min-w-0 flex-1 items-center gap-3 rounded-lg px-2 py-1', link)}
			>
				{#if data.site.theme?.icon}
					<img
						src="/api/site/icon?v={data.site.theme.icon}"
						alt=""
						class="size-10 shrink-0 rounded-lg"
					/>
				{:else}
					<span
						class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-primary/10 font-display text-xl text-primary"
						aria-hidden="true">{data.site.name.trim()[0]?.toUpperCase()}</span
					>
				{/if}
				<span class="line-clamp-2 text-sm leading-tight font-semibold">{data.site.name}</span>
			</a>
			{#if !mobile.current}<NotificationBell />{/if}
		</div>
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
		<!-- solo sul telefono: barra in alto con l'ente, il campanello e il profilo; sul computer
			stanno nel menu a sinistra e la testata delle pagine va in cima, come nel back-office -->
		<header class="sticky top-0 z-30 flex h-14 items-center gap-2 border-b bg-card px-4 md:hidden">
			<a
				href={resolve('/portale')}
				class={cn('min-w-0 flex-1 truncate rounded-sm font-[650]', link)}>{data.site.name}</a
			>
			{#if mobile.current}<NotificationBell />{/if}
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
				'@container/contenuto flex w-full flex-1 flex-col gap-6 p-4 outline-none sm:p-6',
				// sugli schermi grandi il contenuto resta largo al massimo 80rem, centrato; la testata
				// (`data-bleed`) va comunque da bordo a bordo, come la sua linea
				'[&>*:not([data-bleed])]:mx-auto [&>*:not([data-bleed])]:w-full [&>*:not([data-bleed])]:max-w-7xl',
				'[&>*]:[--portal-bleed:calc((100cqw-min(100cqw,80rem))/2+1rem)] sm:[&>*]:[--portal-bleed:calc((100cqw-min(100cqw,80rem))/2+1.5rem)]'
			)}
		>
			<PaymentReturn />
			<!-- un modulo salvato o annullato si ridisegna dai dati caricati, come nel back-office -->
			{#key formView.key}{@render children()}{/key}
		</main>
	</div>

	<!-- telefono: la barra di navigazione flottante, staccata dai bordi -->
	<nav
		aria-label={m.portal_nav()}
		class="fixed inset-x-3 bottom-[calc(0.75rem+env(safe-area-inset-bottom))] z-30 grid grid-cols-5 gap-1 rounded-2xl border bg-card/95 p-1.5 shadow-lg backdrop-blur md:hidden"
	>
		{#each bar as i (i.href)}
			{@const on = isActive(i, path)}
			<!-- eslint-disable svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() (nav.ts o chi chiama) -->
			<a
				href={i.href}
				aria-current={on ? 'page' : undefined}
				class={cn(
					'flex min-h-14 flex-col items-center justify-center gap-0.5 rounded-xl text-[0.6875rem] font-medium text-muted-foreground',
					on && 'bg-primary/10 text-primary',
					link
				)}
			>
				<i.icon class="size-5" aria-hidden="true" />
				{(i.short ?? i.label)()}
			</a>
			<!-- eslint-enable svelte/no-navigation-without-resolve -->
		{/each}
	</nav>
</div>
