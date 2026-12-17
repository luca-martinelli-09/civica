<script lang="ts">
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import RichText from '#lib/components/app/rich-text.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Il testo dell'informativa di un consenso: quella in vigore e, se il consenso è stato dato a
	 * una versione precedente, anche quella. Si scorre dentro la finestra, anche sul telefono.
	 */
	let {
		open = $bindable(false),
		person,
		consent
	}: { open?: boolean; person: string; consent: Schemas['PersonConsent'] | null } = $props();

	type Notice = Schemas['Notice'];
	let notices = $state<{ notice: Notice; accepted: boolean }[]>([]);
	let error = $state<string | null>(null);
	let loading = $state(false);

	$effect(() => {
		if (open && consent) load(consent);
	});
	async function load(c: Schemas['PersonConsent']) {
		const accepted = c.older_version ? c.history.findLast((a) => a.granted)?.notice_id : undefined;
		loading = true;
		error = null;
		try {
			const ids = [c.notice_id, ...(accepted ? [accepted] : [])];
			const read = await Promise.all(
				ids.map((id) => api<Notice>(`/portal/people/${person}/notices/${id}`))
			);
			notices = read.map((notice) => ({ notice, accepted: notice.id === accepted }));
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			loading = false;
		}
	}
</script>

<Dialog.Root bind:open>
	<Dialog.Content class="flex max-h-[90svh] flex-col sm:max-w-4xl">
		<Dialog.Header>
			<Dialog.Title>{consent?.title}</Dialog.Title>
			{#if consent?.older_version}
				<Dialog.Description>{m.portal_data_notice_older()}</Dialog.Description>
			{/if}
		</Dialog.Header>
		<div class="-mx-6 min-h-0 flex-1 overflow-y-auto overscroll-contain px-6">
			{#if loading}
				<div class="flex justify-center py-6" role="status"><Spinner /></div>
			{:else if error}
				<ErrorAlert message={error} />
			{:else}
				{#each notices as { notice, accepted } (notice.id)}
					<section class="flex flex-col gap-2 py-3 first:pt-0" aria-labelledby="notice-{notice.id}">
						<h3 id="notice-{notice.id}" class="text-sm font-medium">
							{accepted
								? m.portal_data_notice_accepted({ version: notice.version })
								: m.portal_data_notice_current({ version: notice.version })}
							{#if notice.published_at}
								<span class="font-normal text-muted-foreground">
									· {date(notice.published_at)}</span
								>
							{/if}
						</h3>
						<RichText html={notice.body} />
					</section>
				{/each}
			{/if}
		</div>
		<Dialog.Footer>
			<Button variant="outline" class="min-h-11" onclick={() => (open = false)}>{m.close()}</Button>
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>
