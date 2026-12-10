<script lang="ts">
	import LifeBuoyIcon from '@lucide/svelte/icons/life-buoy';
	import LockIcon from '@lucide/svelte/icons/lock';
	import AppSidebar from '#lib/components/app/app-sidebar.svelte';
	import SectionTabs from '#lib/components/app/section-tabs.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as Sidebar from '#lib/components/ui/sidebar/index.js';
	import { applyAccountLanguage } from '#lib/language.js';
	import { m } from '#lib/paraglide/messages.js';
	import { afterNavigate } from '$app/navigation';
	import { navigating } from '$app/state';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();
	$effect(() => applyAccountLanguage(data.me));

	// cambiando pagina il focus va al titolo, come la lettura di una pagina nuova; non quando
	// cambia solo la ricerca (filtri, schede) per non togliere il focus a chi sta scrivendo
	afterNavigate(({ from, to, type }) => {
		if (type === 'enter' || from?.url.pathname === to?.url.pathname) return;
		const h1 = document.querySelector<HTMLElement>('#contenuto h1');
		if (!h1) return;
		h1.tabIndex = -1;
		h1.focus({ preventScroll: true });
	});
</script>

<a
	href="#contenuto"
	class="sr-only z-50 rounded-md bg-primary px-3 py-2 text-primary-foreground focus:not-sr-only focus:fixed focus:top-2 focus:left-2"
	>{m.skip_to_content()}</a
>
{#if navigating.to}
	<!-- compare solo se il caricamento dura (ritardo nel CSS) -->
	<div class="load-bar" aria-hidden="true"></div>
{/if}
<Sidebar.Provider>
	{#if !data.me.two_factor_setup_required}
		<AppSidebar me={data.me} />
	{/if}
	<Sidebar.Inset class="min-w-0 bg-background">
		{#if !data.me.two_factor_setup_required}
			<header class="flex h-12 shrink-0 items-center gap-2 border-b px-4 md:hidden">
				<Sidebar.Trigger aria-label={m.nav_menu()} />
			</header>
		{/if}
		<div id="contenuto" tabindex="-1" class="flex flex-1 flex-col gap-6 p-4 outline-none sm:p-6">
			{#if data.me.read_only}
				<Alert.Root variant="destructive" role="status">
					<LockIcon />
					<Alert.Title>{m.readonly_banner()}</Alert.Title>
					<Alert.Description>
						<p>{m.readonly_banner_hint()}</p>
					</Alert.Description>
				</Alert.Root>
			{/if}
			{#if data.me.support_operator}
				<Alert.Root role="status">
					<LifeBuoyIcon />
					<Alert.Title>{m.support_banner({ name: data.me.support_operator })}</Alert.Title>
					<Alert.Description>{m.support_banner_hint()}</Alert.Description>
				</Alert.Root>
			{/if}
			<SectionTabs hidden={data.me.hidden_modules} />
			{@render children()}
		</div>
	</Sidebar.Inset>
</Sidebar.Provider>
