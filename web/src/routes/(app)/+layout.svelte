<script lang="ts">
	import LifeBuoyIcon from '@lucide/svelte/icons/life-buoy';
	import LockIcon from '@lucide/svelte/icons/lock';
	import AppSidebar from '#lib/components/app/app-sidebar.svelte';
	import SectionTabs from '#lib/components/app/section-tabs.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as Sidebar from '#lib/components/ui/sidebar/index.js';
	import { applyAccountLanguage } from '#lib/language.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();
	$effect(() => applyAccountLanguage(data.me));
</script>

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
		<div class="flex flex-1 flex-col gap-6 p-4 sm:p-6">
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
