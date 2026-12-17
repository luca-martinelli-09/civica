<script lang="ts">
	import LockIcon from '@lucide/svelte/icons/lock';
	import SearchIcon from '@lucide/svelte/icons/search';
	import GlobalSearch from '#lib/components/app/global-search.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { searchDialog } from '#lib/search-dialog.svelte.js';
	import { formView } from '#lib/form-view.svelte.js';
	import AppSidebar from '#lib/components/app/app-sidebar.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as Sidebar from '#lib/components/ui/sidebar/index.js';
	import { applyAccountLanguage } from '#lib/language.js';
	import { m } from '#lib/paraglide/messages.js';
	import { afterNavigate } from '$app/navigation';
	import { navigating, page } from '$app/state';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();
	// la ricerca trova persone e organizzazioni
	const searches = $derived(data.me.permissions.includes('person.read'));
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
				<span class="min-w-0 flex-1 truncate text-sm font-medium"
					>{page.data.site?.name || data.me.tenant_slug}</span
				>
				{#if searches}
					<Button
						variant="ghost"
						size="icon"
						aria-label={m.search_open()}
						onclick={() => (searchDialog.open = true)}
					>
						<SearchIcon />
					</Button>
				{/if}
			</header>
			{#if searches}<GlobalSearch />{/if}
		{/if}
		<!-- un contenitore (`@container`): la barra dei moduli prende tutta la sua larghezza -->
		<div
			id="contenuto"
			tabindex="-1"
			class="@container/contenuto flex flex-1 flex-col gap-6 p-4 outline-none sm:p-6"
		>
			{#if data.me.read_only}
				<Alert.Root variant="destructive" role="status">
					<LockIcon />
					<Alert.Title>{m.readonly_banner()}</Alert.Title>
					<Alert.Description>
						<p>{m.readonly_banner_hint()}</p>
					</Alert.Description>
				</Alert.Root>
			{/if}
			<!-- un modulo salvato o annullato ridisegna la pagina dai dati caricati; passando a un altro
			     oggetto della stessa pagina (da /persone/A a /persone/B) si riparte da zero, così nessuno
			     stato preso dai dati di prima resta indietro -->
			{#key `${page.url.pathname}#${formView.key}`}{@render children()}{/key}
		</div>
	</Sidebar.Inset>
</Sidebar.Provider>
