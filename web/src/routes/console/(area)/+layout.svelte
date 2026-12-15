<script lang="ts">
	import { afterNavigate } from '$app/navigation';
	import { navigating } from '$app/state';
	import ShieldOffIcon from '@lucide/svelte/icons/shield-off';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as Sidebar from '#lib/components/ui/sidebar/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import ConsoleSidebar from './console-sidebar.svelte';
	import type { LayoutProps } from './$types';

	/** La console con la stessa impaginazione del back-office dell'ente: barra laterale e contenuto. */
	let { data, children }: LayoutProps = $props();

	// cambiando pagina il focus va al titolo, come nel back-office dell'ente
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
	<div class="load-bar" aria-hidden="true"></div>
{/if}
<Sidebar.Provider>
	<ConsoleSidebar me={data.me} />
	<Sidebar.Inset class="min-w-0 bg-background">
		<header class="flex h-12 shrink-0 items-center gap-2 border-b px-4 md:hidden">
			<Sidebar.Trigger aria-label={m.nav_menu()} />
			<span class="min-w-0 flex-1 truncate text-sm font-medium">{m.console_title()}</span>
		</header>
		<!-- un contenitore (`@container`): la barra dei moduli prende tutta la sua larghezza -->
		<div
			id="contenuto"
			tabindex="-1"
			class="@container/contenuto flex flex-1 flex-col gap-6 p-4 outline-none sm:p-6"
		>
			{#if !data.me.two_factor}
				<Alert.Root variant="destructive" role="status">
					<ShieldOffIcon />
					<Alert.Title>{m.console_two_factor_off()}</Alert.Title>
					<Alert.Description>
						<p>{m.console_two_factor_off_hint()}</p>
					</Alert.Description>
				</Alert.Root>
			{/if}
			{@render children()}
		</div>
	</Sidebar.Inset>
</Sidebar.Provider>
