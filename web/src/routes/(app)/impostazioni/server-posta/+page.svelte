<script lang="ts">
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';
	import { encryptions } from './encryptions.js';
	import ReplyDialog from './reply-dialog.svelte';
	import ServerDialog from './server-dialog.svelte';
	import TelegramDialog from './telegram-dialog.svelte';
	import type { PageProps } from './$types';

	/** Da dove partono le email: il server e il mittente dell'ente, o quelli dell'installazione. */
	let { data }: PageProps = $props();

	const server = $derived(data.mail.server);

	const replyTo = $derived(data.mail.reply_to);

	let dialog: ServerDialog;
	let replyDialog: ReplyDialog;
	let telegramDialog: TelegramDialog;
	let confirmation = $state<Confirmation | null>(null);
	let testing = $state(false);
	let failed = $state<string | null>(null);

	async function test() {
		testing = true;
		failed = null;
		try {
			const { recipient } = await api<Schemas['MailServerTest']>('/mail-server/tests', {
				method: 'POST'
			});
			toast(m.mail_server_test_sent({ email: recipient }));
		} catch (e) {
			failed =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		} finally {
			testing = false;
		}
	}
</script>

<svelte:head><title>{m.mail_server_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.mail_server_title()} description={m.mail_server_description()} />

<PageSection title={m.mail_server_sender()}>
	{#snippet action()}
		<div class="flex flex-wrap gap-2">
			<Button variant="outline" size="sm" disabled={testing} onclick={test}>
				{#if testing}<Spinner data-icon="inline-start" />{/if}
				{m.mail_server_test()}
			</Button>
			<Button variant="outline" size="sm" onclick={() => dialog.edit(server)}>
				{server ? m.edit() : m.mail_server_set()}
			</Button>
			{#if server}
				<Button
					variant="ghost"
					size="sm"
					onclick={() =>
						(confirmation = {
							title: m.mail_server_delete_confirm(),
							detail: m.mail_server_delete_hint({ from: data.mail.default_from }),
							run: () => api('/mail-server', { method: 'DELETE' })
						})}>{m.delete()}</Button
				>
			{/if}
		</div>
	{/snippet}
	<div>
		{#if server}<Chip tone="success">{m.mail_server_own()}</Chip>
		{:else}<Chip tone="muted">{m.mail_server_default()}</Chip>{/if}
	</div>
	<DescList
		items={server
			? [
					{
						label: m.mail_server_from(),
						value: `${server.from_name} <${server.from_address}>`
					},
					{ label: m.mail_server_host(), value: `${server.host}:${server.port}` },
					{ label: m.mail_server_encryption(), value: encryptions[server.encryption]?.() },
					{ label: m.mail_server_username(), value: server.username }
				]
			: [{ label: m.mail_server_from(), value: data.mail.default_from }]}
	/>
	{#if failed}<ErrorAlert message={failed} />{/if}
</PageSection>

<PageSection title={m.mail_reply_title()}>
	{#snippet description()}{m.mail_reply_hint()}{/snippet}
	{#snippet action()}
		<div class="flex flex-wrap gap-2">
			<Button variant="outline" size="sm" onclick={() => replyDialog.edit(replyTo)}>
				{replyTo ? m.edit() : m.mail_reply_set()}
			</Button>
			{#if replyTo}
				<Button
					variant="ghost"
					size="sm"
					onclick={() =>
						(confirmation = {
							title: m.mail_reply_delete_confirm(),
							detail: m.mail_reply_delete_hint(),
							run: () =>
								api('/mail-server/reply-to', {
									method: 'PUT',
									body: { address: null } satisfies Schemas['MailReplyToInput']
								})
						})}>{m.delete()}</Button
				>
			{/if}
		</div>
	{/snippet}
	<DescList items={[{ label: m.mail_reply_to(), value: replyTo ?? m.mail_reply_default() }]} />
</PageSection>

<PageSection title={m.tg_title()}>
	{#snippet description()}{m.tg_hint()}{/snippet}
	{#snippet action()}
		<div class="flex flex-wrap gap-2">
			<Button variant="outline" size="sm" onclick={() => telegramDialog.edit()}>
				{data.telegram.username ? m.edit() : m.tg_set()}
			</Button>
			{#if data.telegram.username}
				<Button
					variant="ghost"
					size="sm"
					onclick={() =>
						(confirmation = {
							title: m.tg_delete_confirm(),
							detail: m.tg_delete_hint(),
							run: () => api('/telegram-bot', { method: 'DELETE' })
						})}>{m.delete()}</Button
				>
			{/if}
		</div>
	{/snippet}
	<div>
		{#if data.telegram.username}<Chip tone="success">{m.tg_own()}</Chip>
		{:else if data.telegram.platform_bot}<Chip tone="muted">{m.tg_platform()}</Chip>
		{:else}<Chip tone="muted">{m.tg_none()}</Chip>{/if}
	</div>
	{#if data.telegram.username}
		<DescList items={[{ label: m.tg_username(), value: `@${data.telegram.username}` }]} />
	{/if}
</PageSection>

<ReplyDialog bind:this={replyDialog} />
<TelegramDialog bind:this={telegramDialog} />
<ServerDialog bind:this={dialog} />
<ConfirmDialog bind:confirmation />
