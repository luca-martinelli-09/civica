<script lang="ts">
	import NotificationBell from '#lib/components/app/notification-bell.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api } from '#lib/api.js';
	import { leaveDevice } from '#lib/register-queue.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { applyAccountLanguage } from '#lib/language.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();
	$effect(() => applyAccountLanguage(data.me));

	async function logout() {
		await leaveDevice();
		await api('/auth/logout', { method: 'POST' });
		await goto(resolve('/login'));
	}
</script>

<div class="min-h-dvh bg-background">
	<a
		href="#contenuto"
		class="sr-only focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-50 focus:rounded-md focus:bg-card focus:px-3 focus:py-2 focus:shadow"
	>
		{m.skip_to_content()}
	</a>
	<header class="border-b bg-card">
		<div
			class="mx-auto flex max-w-2xl flex-wrap items-center justify-between gap-x-2 gap-y-1 px-4 py-3"
		>
			<a
				href={resolve('/portale')}
				class="truncate rounded-sm font-[650] outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
				>{data.site.name}</a
			>
			<nav class="-mx-2 flex flex-wrap items-center gap-1 text-sm">
				<Button variant="ghost" size="sm" href={resolve('/portale/iscrizione')}
					>{m.portal_enroll()}</Button
				>
				<Button variant="ghost" size="sm" href={resolve('/portale/prenota')}
					>{m.booking_nav()}</Button
				>
				<Button variant="ghost" size="sm" href={resolve('/portale/730')}>{m.portal_tax()}</Button>
				<NotificationBell />
				<Button variant="ghost" size="sm" onclick={logout}>{m.logout()}</Button>
			</nav>
		</div>
	</header>
	<main
		id="contenuto"
		tabindex="-1"
		class="mx-auto flex max-w-2xl flex-col gap-4 px-4 py-6 outline-none"
	>
		{@render children()}
	</main>
</div>
