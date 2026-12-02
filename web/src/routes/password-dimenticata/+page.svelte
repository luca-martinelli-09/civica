<script lang="ts">
	import EmailRequest from '#lib/components/auth/email-request.svelte';
	import { m } from '#lib/paraglide/messages.js';
</script>

<EmailRequest
	endpoint="/auth/password-reset"
	title={m.forgot_title()}
	description={m.forgot_description()}
/>
